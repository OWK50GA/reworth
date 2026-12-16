//! Process-local test adapters. No actual payments, durability, expiry scheduler,
//! bearer credentials, or merchant integration. Never wired into AppState.
use crate::domain::{EntitlementId, EntitlementStatus, TradeId};
use crate::ports::*;
use async_trait::async_trait;
use std::{collections::HashMap, sync::Arc};
use tokio::sync::Mutex;
use uuid::Uuid;

#[derive(Default)]
struct State {
    entitlements: HashMap<EntitlementId, Entitlement>,
    credentials: HashMap<Uuid, Credential>,
    completed: HashMap<TradeId, (Reservation, Credential)>,
    released: HashMap<TradeId, Reservation>,
    reservations: HashMap<TradeId, Reservation>,
}

/// Both store ports share a lock to model a single database transaction.
#[derive(Clone, Default)]
pub struct MemoryStore(Arc<Mutex<State>>);

impl MemoryStore {
    /// Test fixture: an available entitlement with one active owner credential.
    pub async fn seed(&self, id: EntitlementId, owner_id: Uuid) -> PortResult<Credential> {
        let mut state = self.0.lock().await;
        if state.entitlements.contains_key(&id) {
            return Err(PortError::Conflict);
        }
        let credential = Credential {
            id: Uuid::new_v4(),
            entitlement_id: id,
            owner_id,
            active: true,
        };
        state.entitlements.insert(
            id,
            Entitlement {
                id,
                owner_id,
                status: EntitlementStatus::Available,
                reservation: None,
                unit: "unit".to_owned(),
                remaining_units: 1,
            },
        );
        state.credentials.insert(credential.id, credential.clone());
        Ok(credential)
    }
}

#[async_trait]
impl EntitlementStore for MemoryStore {
    async fn get(&self, id: EntitlementId) -> PortResult<Entitlement> {
        self.0
            .lock()
            .await
            .entitlements
            .get(&id)
            .cloned()
            .ok_or(PortError::NotFound)
    }

    async fn reserve(&self, request: Reservation) -> PortResult<Entitlement> {
        let mut state = self.0.lock().await;
        if request.seller_id == request.buyer_id {
            return Err(PortError::Forbidden);
        }
        if state.completed.contains_key(&request.trade_id)
            || state.released.contains_key(&request.trade_id)
        {
            return Err(PortError::Conflict);
        }
        if state
            .reservations
            .get(&request.trade_id)
            .is_some_and(|old| old != &request)
        {
            return Err(PortError::Conflict);
        }
        let entitlement = state
            .entitlements
            .get_mut(&request.entitlement_id)
            .ok_or(PortError::NotFound)?;
        if entitlement.owner_id != request.seller_id {
            return Err(PortError::Forbidden);
        }
        if entitlement.reservation == Some(request) {
            return Ok(entitlement.clone());
        }
        if entitlement.status != EntitlementStatus::Available || entitlement.remaining_units == 0 {
            return Err(PortError::Conflict);
        }
        entitlement.status = EntitlementStatus::Reserved;
        entitlement.reservation = Some(request);
        let result = entitlement.clone();
        state.reservations.insert(request.trade_id, request);
        Ok(result)
    }

    async fn release(&self, request: Reservation) -> PortResult<()> {
        let mut state = self.0.lock().await;
        if let Some(old) = state.released.get(&request.trade_id) {
            return if old == &request {
                Ok(())
            } else {
                Err(PortError::Conflict)
            };
        }
        let entitlement = state
            .entitlements
            .get_mut(&request.entitlement_id)
            .ok_or(PortError::NotFound)?;
        if entitlement.reservation != Some(request) {
            return Err(PortError::Conflict);
        }
        entitlement.status = EntitlementStatus::Available;
        entitlement.reservation = None;
        state.released.insert(request.trade_id, request);
        Ok(())
    }

    async fn complete_transfer(&self, request: Reservation) -> PortResult<Credential> {
        let mut state = self.0.lock().await;
        if let Some((old, credential)) = state.completed.get(&request.trade_id) {
            return if old == &request {
                Ok(credential.clone())
            } else {
                Err(PortError::Conflict)
            };
        }
        let entitlement = state
            .entitlements
            .get_mut(&request.entitlement_id)
            .ok_or(PortError::NotFound)?;
        if entitlement.reservation != Some(request)
            || entitlement.status != EntitlementStatus::Reserved
        {
            return Err(PortError::Conflict);
        }
        if entitlement.remaining_units == 0 {
            return Err(PortError::Conflict);
        }
        entitlement.owner_id = request.buyer_id;
        entitlement.status = EntitlementStatus::Sold;
        entitlement.remaining_units -= 1;
        entitlement.reservation = None;
        for credential in state
            .credentials
            .values_mut()
            .filter(|c| c.entitlement_id == request.entitlement_id)
        {
            credential.active = false;
        }
        let credential = Credential {
            id: Uuid::new_v4(),
            entitlement_id: request.entitlement_id,
            owner_id: request.buyer_id,
            active: true,
        };
        state.credentials.insert(credential.id, credential.clone());
        state
            .completed
            .insert(request.trade_id, (request, credential.clone()));
        Ok(credential)
    }
}

#[async_trait]
impl CredentialStore for MemoryStore {
    async fn credential(&self, id: Uuid) -> PortResult<Credential> {
        self.0
            .lock()
            .await
            .credentials
            .get(&id)
            .cloned()
            .ok_or(PortError::NotFound)
    }

    async fn redeem(&self, id: Uuid, owner_id: Uuid) -> PortResult<()> {
        let mut state = self.0.lock().await;
        let credential = state
            .credentials
            .get(&id)
            .ok_or(PortError::NotFound)?
            .clone();
        if credential.owner_id != owner_id {
            return Err(PortError::Forbidden);
        }
        if !credential.active {
            return Err(PortError::Conflict);
        }
        let entitlement = state
            .entitlements
            .get_mut(&credential.entitlement_id)
            .ok_or(PortError::NotFound)?;
        if entitlement.owner_id != owner_id
            || !matches!(
                entitlement.status,
                EntitlementStatus::Available | EntitlementStatus::Sold
            )
        {
            return Err(PortError::Conflict);
        }
        entitlement.status = EntitlementStatus::Redeemed;
        state
            .credentials
            .get_mut(&id)
            .expect("credential checked under lock")
            .active = false;
        Ok(())
    }

    async fn redeem_entitlement(
        &self,
        entitlement_id: EntitlementId,
        owner_id: Uuid,
    ) -> PortResult<()> {
        let state = self.0.lock().await;
        let credential = state
            .credentials
            .values()
            .find(|credential| {
                credential.entitlement_id == entitlement_id
                    && credential.owner_id == owner_id
                    && credential.active
            })
            .map(|credential| credential.id)
            .ok_or(PortError::NotFound)?;
        drop(state);
        self.redeem(credential, owner_id).await
    }
}

#[derive(Clone, Default)]
pub struct MemoryPaymentRail(Arc<Mutex<HashMap<PaymentId, Invoice>>>);

impl MemoryPaymentRail {
    async fn change(
        &self,
        id: PaymentId,
        next: InvoiceStatus,
        allowed: &[InvoiceStatus],
    ) -> PortResult<Invoice> {
        let mut invoices = self.0.lock().await;
        let invoice = invoices.get_mut(&id).ok_or(PortError::NotFound)?;
        if invoice.status == next {
            return Ok(invoice.clone());
        }
        if !allowed.contains(&invoice.status) {
            return Err(PortError::Conflict);
        }
        invoice.status = next;
        Ok(invoice.clone())
    }

    /// Explicit simulation hook, absent from PaymentRail. No funds move.
    pub async fn simulate_receive(&self, id: PaymentId) -> PortResult<Invoice> {
        self.change(id, InvoiceStatus::Received, &[InvoiceStatus::Open])
            .await
    }

    /// Simulates unpaid invoice expiry only, NOT held TLC timeout semantics.
    pub async fn simulate_unpaid_expiry(&self, id: PaymentId) -> PortResult<Invoice> {
        self.change(id, InvoiceStatus::Expired, &[InvoiceStatus::Open])
            .await
    }
}

#[async_trait]
impl PaymentRail for MemoryPaymentRail {
    async fn create_invoice(&self, request: InvoiceRequest) -> PortResult<Invoice> {
        let mut invoices = self.0.lock().await;
        if let Some(old) = invoices.get(&request.payment_id) {
            return if old.request == request {
                Ok(old.clone())
            } else {
                Err(PortError::Conflict)
            };
        }
        let invoice = Invoice {
            payment_request: format!("memory-only:{}", request.payment_id.0),
            request,
            status: InvoiceStatus::Open,
        };
        invoices.insert(invoice.request.payment_id, invoice.clone());
        Ok(invoice)
    }
    async fn invoice(&self, id: PaymentId) -> PortResult<Invoice> {
        self.0
            .lock()
            .await
            .get(&id)
            .cloned()
            .ok_or(PortError::NotFound)
    }
    async fn settle(&self, id: PaymentId) -> PortResult<Invoice> {
        self.change(id, InvoiceStatus::Settled, &[InvoiceStatus::Received])
            .await
    }
    async fn cancel(&self, id: PaymentId) -> PortResult<Invoice> {
        self.change(
            id,
            InvoiceStatus::Cancelled,
            &[InvoiceStatus::Open, InvoiceStatus::Received],
        )
        .await
    }
}
