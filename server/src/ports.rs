//! Infrastructure-independent contracts. No HTTP or Fiber RPC types cross this boundary.
use async_trait::async_trait;
use std::num::NonZeroU64;
use thiserror::Error;
use uuid::Uuid;

use crate::domain::{EntitlementId, EntitlementStatus, TradeId};

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PortError {
    #[error("record not found")]
    NotFound,
    #[error("operation conflicts with current state or a previous request")]
    Conflict,
    #[error("operation is not authorized")]
    Forbidden,
    #[error("adapter unavailable; outcome may be unknown")]
    Unavailable,
}

pub type PortResult<T> = Result<T, PortError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reservation {
    pub entitlement_id: EntitlementId,
    pub trade_id: TradeId,
    pub seller_id: Uuid,
    pub buyer_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entitlement {
    pub id: EntitlementId,
    pub owner_id: Uuid,
    pub status: EntitlementStatus,
    pub reservation: Option<Reservation>,
    pub unit: String,
    pub remaining_units: u64,
}

/// Credential metadata, not a bearer token. Token generation/hashing is deferred.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Credential {
    pub id: Uuid,
    pub entitlement_id: EntitlementId,
    pub owner_id: Uuid,
    pub active: bool,
}

#[async_trait]
pub trait EntitlementStore: Send + Sync {
    async fn get(&self, id: EntitlementId) -> PortResult<Entitlement>;
    /// Compare owner and availability atomically. Exact retries are idempotent.
    async fn reserve(&self, request: Reservation) -> PortResult<Entitlement>;
    /// Only the matching reservation can release this entitlement.
    async fn release(&self, request: Reservation) -> PortResult<()>;
    /// Atomically change owner, revoke old credentials, and create the buyer's
    /// credential. Exact retries return the original credential. The trusted
    /// application service must verify settlement and transfer authority first.
    /// This operation cannot make an external payment atomic with storage.
    async fn complete_transfer(&self, request: Reservation) -> PortResult<Credential>;
}

#[async_trait]
pub trait CredentialStore: Send + Sync {
    async fn credential(&self, id: Uuid) -> PortResult<Credential>;
    /// Internal operation after caller authorization, not a public redemption API.
    /// Atomically consume a credential and mark its entitlement redeemed.
    async fn redeem(&self, id: Uuid, owner_id: Uuid) -> PortResult<()>;
    /// Consume the active credential belonging to this entitlement and owner.
    /// Implementations must revoke the credential and record redemption atomically.
    async fn redeem_entitlement(
        &self,
        entitlement_id: EntitlementId,
        owner_id: Uuid,
    ) -> PortResult<()>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PaymentId(pub Uuid);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvoiceRequest {
    /// Caller persists this id before requesting an invoice; retries reuse it.
    pub payment_id: PaymentId,
    pub trade_id: TradeId,
    /// Initial scope: native CKB only, integer shannons, no floating point.
    pub amount_shannons: NonZeroU64,
}

/// Recipient invoice observations, distinct from payer payment status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvoiceStatus {
    Open,
    Received,
    Settled,
    Cancelled,
    Expired,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invoice {
    pub request: InvoiceRequest,
    pub payment_request: String,
    pub status: InvoiceStatus,
}

#[async_trait]
pub trait PaymentRail: Send + Sync {
    /// Exact retries return the same invoice; changed parameters conflict.
    async fn create_invoice(&self, request: InvoiceRequest) -> PortResult<Invoice>;
    /// Observations may skip intermediate states. Errors must not mean unpaid.
    async fn invoice(&self, id: PaymentId) -> PortResult<Invoice>;
    /// Request settlement of held funds and return the observed status. An
    /// acknowledgement can still yield Received; only Settled confirms payment.
    /// Settlement secrets remain internal to the adapter.
    async fn settle(&self, id: PaymentId) -> PortResult<Invoice>;
    /// Cancellation is not a refund and must fail after settlement.
    async fn cancel(&self, id: PaymentId) -> PortResult<Invoice>;
}
