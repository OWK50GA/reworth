//! Contract/workflow tests with explicitly simulated payments, not Fiber tests.
use server::{
    adapters::memory::*,
    domain::{EntitlementId, EntitlementStatus, TradeId},
    ports::*,
};
use uuid::Uuid;

async fn fixture() -> (MemoryStore, Reservation, Credential) {
    let store = MemoryStore::default();
    let request = Reservation {
        entitlement_id: EntitlementId(Uuid::new_v4()),
        trade_id: TradeId(Uuid::new_v4()),
        seller_id: Uuid::new_v4(),
        buyer_id: Uuid::new_v4(),
    };
    let credential = store
        .seed(request.entitlement_id, request.seller_id)
        .await
        .unwrap();
    (store, request, credential)
}

fn invoice_request(trade_id: TradeId) -> InvoiceRequest {
    InvoiceRequest {
        payment_id: PaymentId(Uuid::new_v4()),
        trade_id,
        amount_shannons: 1_000_000.try_into().unwrap(),
    }
}

#[tokio::test]
async fn purchase_rotates_credentials_and_retries_do_not_duplicate_transfer() {
    let (memory, reservation, seller_credential) = fixture().await;
    let store: &dyn EntitlementStore = &memory;
    let credentials: &dyn CredentialStore = &memory;
    let simulated = MemoryPaymentRail::default();
    let rail: &dyn PaymentRail = &simulated;
    store.reserve(reservation).await.unwrap();
    let invoice = rail
        .create_invoice(invoice_request(reservation.trade_id))
        .await
        .unwrap();
    simulated
        .simulate_receive(invoice.request.payment_id)
        .await
        .unwrap();
    rail.settle(invoice.request.payment_id).await.unwrap();
    assert_eq!(
        rail.invoice(invoice.request.payment_id)
            .await
            .unwrap()
            .status,
        InvoiceStatus::Settled
    );
    let buyer_credential = store.complete_transfer(reservation).await.unwrap();
    assert_eq!(
        store.complete_transfer(reservation).await.unwrap(),
        buyer_credential
    );
    assert_eq!(
        store
            .get(reservation.entitlement_id)
            .await
            .unwrap()
            .owner_id,
        reservation.buyer_id
    );
    assert_eq!(
        store
            .get(reservation.entitlement_id)
            .await
            .unwrap()
            .remaining_units,
        0
    );
    assert!(
        !credentials
            .credential(seller_credential.id)
            .await
            .unwrap()
            .active
    );
    assert_eq!(
        credentials
            .redeem(seller_credential.id, reservation.seller_id)
            .await,
        Err(PortError::Conflict)
    );
    assert_eq!(
        credentials
            .redeem(buyer_credential.id, reservation.seller_id)
            .await,
        Err(PortError::Forbidden)
    );
    credentials
        .redeem(buyer_credential.id, reservation.buyer_id)
        .await
        .unwrap();
    assert_eq!(
        credentials
            .redeem(buyer_credential.id, reservation.buyer_id)
            .await,
        Err(PortError::Conflict)
    );
    // A late completion retry must never reactivate a redeemed credential.
    store.complete_transfer(reservation).await.unwrap();
    assert!(
        !credentials
            .credential(buyer_credential.id)
            .await
            .unwrap()
            .active
    );
    assert_eq!(
        store.get(reservation.entitlement_id).await.unwrap().status,
        EntitlementStatus::Redeemed
    );
}

#[tokio::test]
async fn competing_buyers_have_exactly_one_winner() {
    let (store, first, _) = fixture().await;
    let second = Reservation {
        trade_id: TradeId(Uuid::new_v4()),
        buyer_id: Uuid::new_v4(),
        ..first
    };
    let (a, b) = tokio::join!(store.reserve(first), store.reserve(second));
    assert_eq!(usize::from(a.is_ok()) + usize::from(b.is_ok()), 1);
    let (winner, loser) = if a.is_ok() {
        (first, second)
    } else {
        (second, first)
    };
    store.reserve(winner).await.unwrap();
    assert_eq!(store.release(loser).await, Err(PortError::Conflict));
    assert_eq!(
        store.complete_transfer(loser).await,
        Err(PortError::Conflict)
    );
}

#[tokio::test]
async fn cancellation_releases_without_changing_owner_or_credential() {
    let (store, reservation, credential) = fixture().await;
    let rail = MemoryPaymentRail::default();
    store.reserve(reservation).await.unwrap();
    assert_eq!(
        store.redeem(credential.id, reservation.seller_id).await,
        Err(PortError::Conflict)
    );
    let invoice = rail
        .create_invoice(invoice_request(reservation.trade_id))
        .await
        .unwrap();
    rail.simulate_receive(invoice.request.payment_id)
        .await
        .unwrap();
    rail.cancel(invoice.request.payment_id).await.unwrap();
    rail.cancel(invoice.request.payment_id).await.unwrap();
    assert_eq!(
        rail.settle(invoice.request.payment_id).await,
        Err(PortError::Conflict)
    );
    store.release(reservation).await.unwrap();
    store.release(reservation).await.unwrap();
    assert_eq!(store.reserve(reservation).await, Err(PortError::Conflict));
    assert!(store.credential(credential.id).await.unwrap().active);
    let next = Reservation {
        trade_id: TradeId(Uuid::new_v4()),
        ..reservation
    };
    store.reserve(next).await.unwrap();
    store.release(reservation).await.unwrap(); // stale retry cannot release next trade
    assert_eq!(
        store
            .get(reservation.entitlement_id)
            .await
            .unwrap()
            .reservation,
        Some(next)
    );
}

#[tokio::test]
async fn payment_idempotency_and_terminal_states() {
    let rail = MemoryPaymentRail::default();
    let request = invoice_request(TradeId(Uuid::new_v4()));
    let invoice = rail.create_invoice(request.clone()).await.unwrap();
    assert_eq!(rail.create_invoice(request.clone()).await.unwrap(), invoice);
    let changed = InvoiceRequest {
        amount_shannons: 2.try_into().unwrap(),
        ..request.clone()
    };
    assert_eq!(rail.create_invoice(changed).await, Err(PortError::Conflict));
    assert_eq!(
        rail.settle(request.payment_id).await,
        Err(PortError::Conflict)
    );
    rail.simulate_receive(request.payment_id).await.unwrap();
    assert_eq!(
        rail.simulate_unpaid_expiry(request.payment_id).await,
        Err(PortError::Conflict)
    );
    rail.settle(request.payment_id).await.unwrap();
    rail.settle(request.payment_id).await.unwrap();
    assert_eq!(
        rail.cancel(request.payment_id).await,
        Err(PortError::Conflict)
    );
    assert_eq!(
        rail.invoice(PaymentId(Uuid::new_v4())).await,
        Err(PortError::NotFound)
    );
}

#[tokio::test]
async fn unpaid_cancellation_and_expiry_prevent_later_receipt() {
    let rail = MemoryPaymentRail::default();
    for expire in [false, true] {
        let invoice = rail
            .create_invoice(invoice_request(TradeId(Uuid::new_v4())))
            .await
            .unwrap();
        let id = invoice.request.payment_id;
        if expire {
            rail.simulate_unpaid_expiry(id).await.unwrap();
        } else {
            rail.cancel(id).await.unwrap();
        }
        assert_eq!(rail.simulate_receive(id).await, Err(PortError::Conflict));
        assert_eq!(rail.settle(id).await, Err(PortError::Conflict));
    }
}

#[tokio::test]
async fn reservations_reject_wrong_owners_and_reused_trade_ids() {
    let (store, request, _) = fixture().await;
    assert_eq!(
        store
            .reserve(Reservation {
                seller_id: Uuid::new_v4(),
                ..request
            })
            .await,
        Err(PortError::Forbidden)
    );
    assert_eq!(
        store
            .reserve(Reservation {
                buyer_id: request.seller_id,
                ..request
            })
            .await,
        Err(PortError::Forbidden)
    );
    store.reserve(request).await.unwrap();
    let other = EntitlementId(Uuid::new_v4());
    store.seed(other, request.seller_id).await.unwrap();
    assert_eq!(
        store
            .reserve(Reservation {
                entitlement_id: other,
                ..request
            })
            .await,
        Err(PortError::Conflict)
    );
    store.complete_transfer(request).await.unwrap();
    assert_eq!(
        store
            .complete_transfer(Reservation {
                buyer_id: Uuid::new_v4(),
                ..request
            })
            .await,
        Err(PortError::Conflict)
    );
}
