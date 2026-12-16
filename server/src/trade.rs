//! Purchase application service. No SQL, HTTP, or Fiber RPC types here.
//! Scope: entitlements whose redemption/transfer Reworth already controls.
use crate::{
    domain::{EntitlementId, TradeId},
    ports::*,
};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use std::{num::NonZeroU64, sync::Arc, time::Duration};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
    pub id: Uuid,
    pub entitlement_id: EntitlementId,
    pub seller_id: Uuid,
    pub amount_shannons: NonZeroU64,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Purchase {
    /// Caller-generated idempotency key, reused on every retry.
    pub trade_id: TradeId,
    pub listing_id: Uuid,
    pub buyer_id: Uuid,
    /// Must match the listing; protects the buyer from a changed quote.
    pub expected_amount_shannons: NonZeroU64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PurchasePhase {
    CreatingInvoice,
    WaitingPayment,
    Settling,
    Completing,
    Completed,
    Cancelling,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurchaseState {
    pub reservation: Reservation,
    pub listing_id: Uuid,
    pub payment: InvoiceRequest,
    pub phase: PurchasePhase,
    pub invoice_address: Option<String>,
    pub reservation_expires_at: DateTime<Utc>,
    pub unresolved: bool,
    pub cancel_requested: bool,
    pub credential_id: Option<Uuid>,
}

#[derive(Debug, Clone)]
pub struct TradeWork {
    pub trade: PurchaseState,
    pub lease_token: Uuid,
}

/// Transaction boundary for reservation + price snapshot + durable work.
/// Caller identities must come from authenticated context, never a request body.
#[async_trait]
pub trait TradeRepository: Send + Sync {
    async fn publish(&self, listing: Listing) -> PortResult<Listing>;
    async fn purchase(
        &self,
        request: Purchase,
        reservation_ttl: Duration,
    ) -> PortResult<PurchaseState>;
    async fn purchase_for_principal(
        &self,
        request: Purchase,
        guest: bool,
        reservation_ttl: Duration,
    ) -> PortResult<PurchaseState> {
        let _ = guest;
        self.purchase(request, reservation_ttl).await
    }
    async fn get_purchase(&self, id: TradeId, actor: Uuid) -> PortResult<PurchaseState>;
    async fn cancel_purchase(&self, id: TradeId, buyer: Uuid) -> PortResult<PurchaseState>;
    async fn get_purchase_for_principal(
        &self,
        id: TradeId,
        actor: Uuid,
        guest: bool,
    ) -> PortResult<PurchaseState> {
        let _ = guest;
        self.get_purchase(id, actor).await
    }
    async fn cancel_purchase_for_principal(
        &self,
        id: TradeId,
        buyer: Uuid,
        guest: bool,
    ) -> PortResult<PurchaseState> {
        let _ = guest;
        self.cancel_purchase(id, buyer).await
    }
    /// Claim one due outbox job with a bounded lease, reclaimable after a crash.
    async fn claim(&self, lease: Duration) -> PortResult<Option<TradeWork>>;
    /// Validate payment identity and atomically apply an observation. A Received
    /// observation durably chooses settle or cancel before any settlement RPC.
    async fn observe(
        &self,
        work: &TradeWork,
        invoice: Invoice,
        retry_after: Duration,
    ) -> PortResult<()>;
    /// Commit ownership, credentials, workflow completion, and outbox together.
    async fn finish(&self, work: &TradeWork) -> PortResult<()>;
    /// Retain the reservation and exact decision on unknown outcomes.
    async fn retry(&self, work: &TradeWork, retry_after: Duration) -> PortResult<()>;
}

pub struct TradeService {
    repository: Arc<dyn TradeRepository>,
    payments: Arc<dyn PaymentRail>,
    reservation_ttl: Duration,
    retry_after: Duration,
    lease: Duration,
}

impl TradeService {
    pub fn new(
        repository: Arc<dyn TradeRepository>,
        payments: Arc<dyn PaymentRail>,
        reservation_ttl: Duration,
        retry_after: Duration,
        lease: Duration,
    ) -> PortResult<Self> {
        if reservation_ttl.is_zero() || lease.is_zero() {
            return Err(PortError::Conflict);
        }
        Ok(Self {
            repository,
            payments,
            reservation_ttl,
            retry_after,
            lease,
        })
    }
    pub async fn publish(&self, listing: Listing) -> PortResult<Listing> {
        self.repository.publish(listing).await
    }
    pub async fn purchase(&self, request: Purchase) -> PortResult<PurchaseState> {
        self.repository
            .purchase(request, self.reservation_ttl)
            .await
    }
    pub async fn purchase_for_principal(
        &self,
        request: Purchase,
        guest: bool,
    ) -> PortResult<PurchaseState> {
        self.repository
            .purchase_for_principal(request, guest, self.reservation_ttl)
            .await
    }
    pub async fn get(&self, id: TradeId, actor: Uuid) -> PortResult<PurchaseState> {
        self.repository.get_purchase(id, actor).await
    }
    pub async fn get_for_principal(
        &self,
        id: TradeId,
        actor: Uuid,
        guest: bool,
    ) -> PortResult<PurchaseState> {
        self.repository
            .get_purchase_for_principal(id, actor, guest)
            .await
    }
    /// Records intent. Does not claim funds have been cancelled or released.
    pub async fn cancel(&self, id: TradeId, buyer: Uuid) -> PortResult<PurchaseState> {
        self.repository.cancel_purchase(id, buyer).await
    }
    pub async fn cancel_for_principal(
        &self,
        id: TradeId,
        buyer: Uuid,
        guest: bool,
    ) -> PortResult<PurchaseState> {
        self.repository
            .cancel_purchase_for_principal(id, buyer, guest)
            .await
    }

    /// Process at most one durable job. Errors preserve work for retry; no lease
    /// is held in a SQL transaction during network operations.
    pub async fn tick(&self) -> PortResult<bool> {
        let Some(work) = self.repository.claim(self.lease).await? else {
            return Ok(false);
        };
        let result = self.process(&work).await;
        if let Err(error) = result {
            // A stale worker may fail this CAS after another worker reclaimed its
            // lease. It must not overwrite that worker's state.
            self.repository.retry(&work, self.retry_after).await?;
            return Err(error);
        }
        Ok(true)
    }

    async fn process(&self, work: &TradeWork) -> PortResult<()> {
        let id = work.trade.payment.payment_id;
        let observed = match work.trade.phase {
            PurchasePhase::CreatingInvoice => {
                self.payments
                    .create_invoice(work.trade.payment.clone())
                    .await?
            }
            PurchasePhase::WaitingPayment => self.payments.invoice(id).await?,
            PurchasePhase::Settling => match self.payments.settle(id).await {
                Ok(invoice) => invoice,
                Err(_) => self.payments.invoice(id).await?,
            },
            PurchasePhase::Cancelling => {
                // Resolve an uncertain create before cancellation. Never release
                // based solely on missing local payment state or elapsed TTL.
                if work.trade.invoice_address.is_none() {
                    self.payments
                        .create_invoice(work.trade.payment.clone())
                        .await?
                } else {
                    match self.payments.cancel(id).await {
                        Ok(invoice) => invoice,
                        Err(_) => self.payments.invoice(id).await?,
                    }
                }
            }
            PurchasePhase::Completing => return self.repository.finish(work).await,
            PurchasePhase::Completed | PurchasePhase::Cancelled => return Err(PortError::Conflict),
        };
        self.repository
            .observe(work, observed, self.retry_after)
            .await
    }

    /// Explicit worker entry point. Phase 6 composition starts this with the real
    /// rail and a shutdown signal; tests use tick for deterministic progress.
    pub async fn run(
        &self,
        poll_interval: Duration,
        mut shutdown: tokio::sync::watch::Receiver<bool>,
    ) -> PortResult<()> {
        if poll_interval.is_zero() {
            return Err(PortError::Conflict);
        }
        let mut interval = tokio::time::interval(poll_interval);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            if *shutdown.borrow() {
                return Ok(());
            }
            tokio::select! {
                biased;
                result = shutdown.changed() => {
                    if result.is_err() || *shutdown.borrow() { return Ok(()); }
                }
                _ = interval.tick() => {
                    if let Err(error) = self.tick().await {
                        tracing::warn!(error = %error, "trade work retained for retry");
                    }
                }
            }
        }
    }
}
