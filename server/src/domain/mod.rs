use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntitlementStatus {
    Draft,
    Available,
    Reserved,
    Sold,
    Redeemed,
    Expired,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TradeStatus {
    Created,
    Reserved,
    PaymentPending,
    Paid,
    Completed,
    Cancelled,
    Failed,
    Unresolved,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaymentStatus {
    InvoicePending,
    InvoiceCreated,
    Inflight,
    Settled,
    Cancelled,
    Failed,
    Unknown,
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum DomainError {
    #[error("invalid entitlement transition from {from:?} to {to:?}")]
    InvalidEntitlementTransition {
        from: EntitlementStatus,
        to: EntitlementStatus,
    },
    #[error("invalid trade transition from {from:?} to {to:?}")]
    InvalidTradeTransition { from: TradeStatus, to: TradeStatus },
    #[error("invalid payment transition from {from:?} to {to:?}")]
    InvalidPaymentTransition {
        from: PaymentStatus,
        to: PaymentStatus,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EntitlementId(pub Uuid);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TradeId(pub Uuid);

impl EntitlementStatus {
    pub fn transition(self, next: Self) -> Result<Self, DomainError> {
        let valid = matches!(
            (self, next),
            (Self::Draft, Self::Available)
                | (Self::Available, Self::Reserved)
                | (Self::Reserved, Self::Available)
                | (Self::Reserved, Self::Sold)
                | (Self::Available, Self::Expired)
                | (Self::Reserved, Self::Expired)
                | (Self::Available, Self::Redeemed)
                | (Self::Sold, Self::Redeemed)
        );

        valid
            .then_some(next)
            .ok_or(DomainError::InvalidEntitlementTransition {
                from: self,
                to: next,
            })
    }
}

impl TradeStatus {
    pub fn transition(self, next: Self) -> Result<Self, DomainError> {
        let valid = matches!(
            (self, next),
            (Self::Created, Self::Reserved)
                | (Self::Reserved, Self::PaymentPending)
                | (Self::Reserved, Self::Cancelled)
                | (Self::PaymentPending, Self::Paid)
                | (Self::PaymentPending, Self::Cancelled)
                | (Self::PaymentPending, Self::Failed)
                | (Self::PaymentPending, Self::Unresolved)
                | (Self::Unresolved, Self::Paid)
                | (Self::Unresolved, Self::Failed)
                | (Self::Paid, Self::Completed)
        );

        valid
            .then_some(next)
            .ok_or(DomainError::InvalidTradeTransition {
                from: self,
                to: next,
            })
    }
}

impl PaymentStatus {
    pub fn transition(self, next: Self) -> Result<Self, DomainError> {
        let valid = matches!(
            (self, next),
            (Self::InvoicePending, Self::InvoiceCreated)
                | (Self::InvoiceCreated, Self::Inflight)
                | (Self::InvoiceCreated, Self::Cancelled)
                | (Self::InvoiceCreated, Self::Failed)
                | (Self::Inflight, Self::Settled)
                | (Self::Inflight, Self::Cancelled)
                | (Self::Inflight, Self::Failed)
                | (Self::Inflight, Self::Unknown)
                | (Self::Unknown, Self::Settled)
                | (Self::Unknown, Self::Cancelled)
                | (Self::Unknown, Self::Failed)
        );

        valid
            .then_some(next)
            .ok_or(DomainError::InvalidPaymentTransition {
                from: self,
                to: next,
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entitlement_purchase_and_redemption_path_is_valid() {
        let status = EntitlementStatus::Draft
            .transition(EntitlementStatus::Available)
            .unwrap()
            .transition(EntitlementStatus::Reserved)
            .unwrap()
            .transition(EntitlementStatus::Sold)
            .unwrap()
            .transition(EntitlementStatus::Redeemed)
            .unwrap();

        assert_eq!(status, EntitlementStatus::Redeemed);
    }

    #[test]
    fn sold_entitlement_cannot_be_reserved_again() {
        let error = EntitlementStatus::Sold.transition(EntitlementStatus::Reserved);

        assert!(matches!(
            error,
            Err(DomainError::InvalidEntitlementTransition {
                from: EntitlementStatus::Sold,
                to: EntitlementStatus::Reserved,
            })
        ));
    }

    #[test]
    fn available_entitlement_can_be_redeemed() {
        assert_eq!(
            EntitlementStatus::Available
                .transition(EntitlementStatus::Redeemed)
                .unwrap(),
            EntitlementStatus::Redeemed
        );
        assert!(
            EntitlementStatus::Reserved
                .transition(EntitlementStatus::Redeemed)
                .is_err()
        );
    }

    #[test]
    fn unresolved_payment_can_recover_without_repeating_charge() {
        let status = TradeStatus::PaymentPending
            .transition(TradeStatus::Unresolved)
            .unwrap()
            .transition(TradeStatus::Paid)
            .unwrap()
            .transition(TradeStatus::Completed)
            .unwrap();

        assert_eq!(status, TradeStatus::Completed);
    }

    #[test]
    fn payment_cannot_settle_before_it_is_inflight() {
        let error = PaymentStatus::InvoiceCreated.transition(PaymentStatus::Settled);

        assert!(matches!(
            error,
            Err(DomainError::InvalidPaymentTransition {
                from: PaymentStatus::InvoiceCreated,
                to: PaymentStatus::Settled,
            })
        ));
    }
}
