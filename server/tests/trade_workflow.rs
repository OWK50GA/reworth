//! Real PostgreSQL workflow tests with explicitly simulated payments.
use async_trait::async_trait;
use chrono::Utc;
use server::{
    adapters::{
        memory::MemoryPaymentRail, postgres::PostgresStore, postgres_trade::PostgresTradeRepository,
    },
    domain::{EntitlementId, EntitlementStatus, TradeId},
    ports::*,
    trade::*,
};
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};
use uuid::Uuid;

struct Database {
    pool: PgPool,
    admin: PgPool,
    schema: String,
}

#[derive(Default)]
struct FaultRail {
    inner: MemoryPaymentRail,
    create_response_lost: AtomicBool,
    unavailable: AtomicBool,
    settle_response_lost: AtomicBool,
    settles: AtomicUsize,
}
#[async_trait]
impl PaymentRail for FaultRail {
    async fn create_invoice(&self, request: InvoiceRequest) -> PortResult<Invoice> {
        let result = self.inner.create_invoice(request).await?;
        if self.create_response_lost.swap(false, Ordering::SeqCst) {
            Err(PortError::Unavailable)
        } else {
            Ok(result)
        }
    }
    async fn invoice(&self, id: PaymentId) -> PortResult<Invoice> {
        if self.unavailable.load(Ordering::SeqCst) {
            Err(PortError::Unavailable)
        } else {
            self.inner.invoice(id).await
        }
    }
    async fn settle(&self, id: PaymentId) -> PortResult<Invoice> {
        self.settles.fetch_add(1, Ordering::SeqCst);
        let result = self.inner.settle(id).await?;
        if self.settle_response_lost.swap(false, Ordering::SeqCst) {
            self.unavailable.store(true, Ordering::SeqCst);
            Err(PortError::Unavailable)
        } else {
            Ok(result)
        }
    }
    async fn cancel(&self, id: PaymentId) -> PortResult<Invoice> {
        if self.unavailable.load(Ordering::SeqCst) {
            Err(PortError::Unavailable)
        } else {
            self.inner.cancel(id).await
        }
    }
}

fn service(repo: Arc<PostgresTradeRepository>, rail: Arc<FaultRail>) -> TradeService {
    TradeService::new(
        repo,
        rail,
        Duration::from_secs(300),
        Duration::ZERO,
        Duration::from_secs(30),
    )
    .unwrap()
}

async fn fixture(
    db: &Database,
) -> (
    Arc<PostgresTradeRepository>,
    Arc<FaultRail>,
    TradeService,
    Listing,
    Purchase,
    Credential,
) {
    let repo = Arc::new(PostgresTradeRepository::new(db.pool.clone()));
    let rail = Arc::new(FaultRail::default());
    let service = service(repo.clone(), rail.clone());
    let listing = Listing {
        id: Uuid::new_v4(),
        entitlement_id: EntitlementId(Uuid::new_v4()),
        seller_id: Uuid::new_v4(),
        amount_shannons: 1_000_000.try_into().unwrap(),
        expires_at: Utc::now() + chrono::Duration::hours(1),
    };
    let credential = db
        .store()
        .create_available(listing.entitlement_id, listing.seller_id)
        .await
        .unwrap();
    let listing = service.publish(listing).await.unwrap();
    let purchase = Purchase {
        trade_id: TradeId(Uuid::new_v4()),
        listing_id: listing.id,
        buyer_id: Uuid::new_v4(),
        expected_amount_shannons: listing.amount_shannons,
    };
    (repo, rail, service, listing, purchase, credential)
}

async fn phase(s: &TradeService, p: Purchase) -> PurchasePhase {
    s.get(p.trade_id, p.buyer_id).await.unwrap().phase
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL; payments are simulated"]
async fn purchase_completes_atomically_and_retries_do_not_duplicate_credentials() {
    let db = Database::new().await;
    let (_, rail, s, listing, p, old) = fixture(&db).await;
    let started = s.purchase(p).await.unwrap();
    assert_eq!(
        db.store().release(started.reservation).await,
        Err(PortError::Conflict)
    );
    assert_eq!(
        db.store().complete_transfer(started.reservation).await,
        Err(PortError::Conflict)
    );
    assert_eq!(s.purchase(p).await.unwrap(), started);
    assert!(s.tick().await.unwrap()); // outbox creates invoice
    rail.inner
        .simulate_receive(started.payment.payment_id)
        .await
        .unwrap();
    s.tick().await.unwrap(); // persist settle decision
    assert_eq!(phase(&s, p).await, PurchasePhase::Settling);
    s.tick().await.unwrap(); // settle + record Paid
    assert_eq!(phase(&s, p).await, PurchasePhase::Completing);
    s.tick().await.unwrap(); // commit ownership + credentials
    assert_eq!(phase(&s, p).await, PurchasePhase::Completed);
    assert!(!s.tick().await.unwrap());
    assert_eq!(s.purchase(p).await.unwrap().phase, PurchasePhase::Completed);
    assert_eq!(
        db.store()
            .get(listing.entitlement_id)
            .await
            .unwrap()
            .owner_id,
        p.buyer_id
    );
    assert!(!db.store().credential(old.id).await.unwrap().active);
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM credentials WHERE active")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM outbox_events WHERE kind = 'entitlement_transferred'",
    )
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert_eq!(count, 1);
    db.finish().await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL; payments are simulated"]
async fn competing_buyers_quote_and_identity_checks() {
    let db = Database::new().await;
    let (_, _, s, _, p, _) = fixture(&db).await;
    assert_eq!(
        s.purchase(Purchase {
            expected_amount_shannons: 1.try_into().unwrap(),
            ..p
        })
        .await,
        Err(PortError::Conflict)
    );
    let other = Purchase {
        trade_id: TradeId(Uuid::new_v4()),
        buyer_id: Uuid::new_v4(),
        ..p
    };
    let (a, b) = tokio::join!(s.purchase(p), s.purchase(other));
    let winner = match (a, b) {
        (Ok(_), Err(PortError::Conflict)) => p,
        (Err(PortError::Conflict), Ok(_)) => other,
        result => panic!("unexpected {result:?}"),
    };
    assert_eq!(
        s.get(winner.trade_id, Uuid::new_v4()).await,
        Err(PortError::Forbidden)
    );
    assert_eq!(
        s.cancel(winner.trade_id, Uuid::new_v4()).await,
        Err(PortError::Forbidden)
    );
    assert_eq!(
        s.purchase(Purchase {
            buyer_id: Uuid::new_v4(),
            ..winner
        })
        .await,
        Err(PortError::Conflict)
    );
    let count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM outbox_events WHERE kind = 'reconcile_trade'")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(count, 1);
    db.finish().await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL; payments are simulated"]
async fn lost_create_response_recovers_with_same_payment_after_service_restart() {
    let db = Database::new().await;
    let (repo, rail, s, _, p, _) = fixture(&db).await;
    let initial = s.purchase(p).await.unwrap();
    rail.create_response_lost.store(true, Ordering::SeqCst);
    assert_eq!(s.tick().await, Err(PortError::Unavailable));
    assert!(s.get(p.trade_id, p.buyer_id).await.unwrap().unresolved);
    drop(s);
    let resumed = service(repo, rail.clone());
    resumed.tick().await.unwrap();
    let state = resumed.get(p.trade_id, p.buyer_id).await.unwrap();
    assert_eq!(state.payment, initial.payment);
    assert_eq!(
        state.invoice_address.unwrap(),
        rail.inner
            .invoice(initial.payment.payment_id)
            .await
            .unwrap()
            .payment_request
    );
    assert!(!state.unresolved);
    db.finish().await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL; payments are simulated"]
async fn unknown_settlement_never_releases_entitlement_and_recovers_after_restart() {
    let db = Database::new().await;
    let (repo, rail, s, listing, p, _) = fixture(&db).await;
    let initial = s.purchase(p).await.unwrap();
    s.tick().await.unwrap();
    rail.inner
        .simulate_receive(initial.payment.payment_id)
        .await
        .unwrap();
    s.tick().await.unwrap();
    rail.settle_response_lost.store(true, Ordering::SeqCst);
    assert_eq!(s.tick().await, Err(PortError::Unavailable));
    assert_eq!(phase(&s, p).await, PurchasePhase::Settling);
    assert_eq!(
        s.cancel(p.trade_id, p.buyer_id).await,
        Err(PortError::Conflict)
    );
    sqlx::query(
        "UPDATE trade_workflows SET reservation_expires_at=clock_timestamp()-interval '1 minute'",
    )
    .execute(&db.pool)
    .await
    .unwrap();
    assert_eq!(
        db.store().get(listing.entitlement_id).await.unwrap().status,
        EntitlementStatus::Reserved
    );
    assert_eq!(
        s.purchase(Purchase {
            trade_id: TradeId(Uuid::new_v4()),
            buyer_id: Uuid::new_v4(),
            ..p
        })
        .await,
        Err(PortError::Conflict)
    );
    drop(s);
    rail.unavailable.store(false, Ordering::SeqCst);
    let resumed = service(repo, rail);
    resumed.tick().await.unwrap();
    resumed.tick().await.unwrap();
    assert_eq!(phase(&resumed, p).await, PurchasePhase::Completed);
    db.finish().await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL; payments are simulated"]
async fn cancellation_waits_for_confirmation_and_stale_retry_preserves_new_reservation() {
    let db = Database::new().await;
    let (_, rail, s, listing, p, old) = fixture(&db).await;
    let initial = s.purchase(p).await.unwrap();
    s.tick().await.unwrap();
    rail.inner
        .simulate_receive(initial.payment.payment_id)
        .await
        .unwrap();
    assert!(
        s.cancel(p.trade_id, p.buyer_id)
            .await
            .unwrap()
            .cancel_requested
    );
    s.tick().await.unwrap();
    assert_eq!(phase(&s, p).await, PurchasePhase::Cancelling);
    rail.unavailable.store(true, Ordering::SeqCst);
    assert_eq!(s.tick().await, Err(PortError::Unavailable));
    assert_eq!(
        db.store().get(listing.entitlement_id).await.unwrap().status,
        EntitlementStatus::Reserved
    );
    rail.unavailable.store(false, Ordering::SeqCst);
    s.tick().await.unwrap();
    assert_eq!(phase(&s, p).await, PurchasePhase::Cancelled);
    assert!(db.store().credential(old.id).await.unwrap().active);
    assert_eq!(rail.settles.load(Ordering::SeqCst), 0);
    let next = Purchase {
        trade_id: TradeId(Uuid::new_v4()),
        buyer_id: Uuid::new_v4(),
        ..p
    };
    s.purchase(next).await.unwrap();
    s.cancel(p.trade_id, p.buyer_id).await.unwrap();
    assert_eq!(
        db.store()
            .get(listing.entitlement_id)
            .await
            .unwrap()
            .reservation
            .unwrap()
            .trade_id,
        next.trade_id
    );
    db.finish().await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL; payments are simulated"]
async fn cancellation_before_invoice_and_reservation_timeout_do_not_settle() {
    for cancel in [true, false] {
        let db = Database::new().await;
        let (_, rail, s, listing, p, _) = fixture(&db).await;
        s.purchase(p).await.unwrap();
        if cancel {
            s.cancel(p.trade_id, p.buyer_id).await.unwrap();
        } else {
            sqlx::query("UPDATE trade_workflows SET reservation_expires_at=clock_timestamp()-interval '1 minute'").execute(&db.pool).await.unwrap();
        }
        s.tick().await.unwrap();
        assert_eq!(phase(&s, p).await, PurchasePhase::Cancelling);
        s.tick().await.unwrap();
        assert_eq!(phase(&s, p).await, PurchasePhase::Cancelled);
        assert_eq!(rail.settles.load(Ordering::SeqCst), 0);
        assert_eq!(
            db.store().get(listing.entitlement_id).await.unwrap().status,
            EntitlementStatus::Available
        );
        db.finish().await;
    }
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL; payments are simulated"]
async fn crashed_worker_lease_is_reclaimed_and_stale_observation_is_rejected() {
    let db = Database::new().await;
    let (repo, rail, s, _, p, _) = fixture(&db).await;
    s.purchase(p).await.unwrap();
    let abandoned = repo.claim(Duration::from_secs(30)).await.unwrap().unwrap();
    assert!(repo.claim(Duration::from_secs(30)).await.unwrap().is_none());
    let invoice = rail
        .create_invoice(abandoned.trade.payment.clone())
        .await
        .unwrap();
    // Model a process dying after RPC but before recording the response.
    sqlx::query("UPDATE trade_workflows SET lease_until=clock_timestamp()-interval '1 second'")
        .execute(&db.pool)
        .await
        .unwrap();
    let replacement = repo.claim(Duration::from_secs(30)).await.unwrap().unwrap();
    assert_ne!(replacement.lease_token, abandoned.lease_token);
    assert_eq!(
        repo.observe(&abandoned, invoice.clone(), Duration::ZERO)
            .await,
        Err(PortError::Conflict)
    );
    assert_eq!(
        repo.retry(&abandoned, Duration::ZERO).await,
        Err(PortError::Conflict)
    );
    repo.observe(&replacement, invoice, Duration::ZERO)
        .await
        .unwrap();
    assert_eq!(phase(&s, p).await, PurchasePhase::WaitingPayment);
    db.finish().await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL; payments are simulated"]
async fn paid_transfer_database_failure_rolls_back_and_retries_without_new_charge() {
    let db = Database::new().await;
    let (_, rail, s, listing, p, old) = fixture(&db).await;
    let initial = s.purchase(p).await.unwrap();
    s.tick().await.unwrap();
    rail.inner
        .simulate_receive(initial.payment.payment_id)
        .await
        .unwrap();
    s.tick().await.unwrap();
    s.tick().await.unwrap();
    sqlx::query("ALTER TABLE outbox_events ADD CONSTRAINT injected_failure CHECK (kind <> 'entitlement_transferred')").execute(&db.pool).await.unwrap();
    assert_eq!(s.tick().await, Err(PortError::Unavailable));
    assert_eq!(
        db.store()
            .get(listing.entitlement_id)
            .await
            .unwrap()
            .owner_id,
        listing.seller_id
    );
    assert!(db.store().credential(old.id).await.unwrap().active);
    assert_eq!(phase(&s, p).await, PurchasePhase::Completing);
    sqlx::query("ALTER TABLE outbox_events DROP CONSTRAINT injected_failure")
        .execute(&db.pool)
        .await
        .unwrap();
    s.tick().await.unwrap();
    assert_eq!(phase(&s, p).await, PurchasePhase::Completed);
    assert_eq!(rail.settles.load(Ordering::SeqCst), 1);
    db.finish().await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL; payments are simulated"]
async fn reservation_and_payment_outbox_are_atomic() {
    let db = Database::new().await;
    let (_, _, s, listing, p, _) = fixture(&db).await;
    sqlx::query("ALTER TABLE outbox_events ADD CONSTRAINT injected_failure CHECK (false)")
        .execute(&db.pool)
        .await
        .unwrap();
    assert_eq!(s.purchase(p).await, Err(PortError::Unavailable));
    assert_eq!(
        db.store().get(listing.entitlement_id).await.unwrap().status,
        EntitlementStatus::Available
    );
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM trades")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(count, 0);
    sqlx::query("ALTER TABLE outbox_events DROP CONSTRAINT injected_failure")
        .execute(&db.pool)
        .await
        .unwrap();
    s.purchase(p).await.unwrap();
    db.finish().await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL; payments are simulated"]
async fn concurrent_cancel_and_received_observation_make_one_durable_decision() {
    let db = Database::new().await;
    let (_, rail, s, _, p, _) = fixture(&db).await;
    let initial = s.purchase(p).await.unwrap();
    s.tick().await.unwrap();
    rail.inner
        .simulate_receive(initial.payment.payment_id)
        .await
        .unwrap();
    let (processed, cancel) = tokio::join!(s.tick(), s.cancel(p.trade_id, p.buyer_id));
    processed.unwrap();
    match phase(&s, p).await {
        PurchasePhase::Settling => {
            assert_eq!(cancel, Err(PortError::Conflict));
            s.tick().await.unwrap();
            s.tick().await.unwrap();
            assert_eq!(phase(&s, p).await, PurchasePhase::Completed);
        }
        PurchasePhase::Cancelling => {
            cancel.unwrap();
            s.tick().await.unwrap();
            assert_eq!(phase(&s, p).await, PurchasePhase::Cancelled);
            assert_eq!(rail.settles.load(Ordering::SeqCst), 0);
        }
        unexpected => panic!("unexpected decision {unexpected:?}"),
    }
    db.finish().await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL; payments are simulated"]
async fn crash_after_payment_settled_before_database_observation_recovers() {
    let db = Database::new().await;
    let (repo, rail, s, _, p, _) = fixture(&db).await;
    let initial = s.purchase(p).await.unwrap();
    s.tick().await.unwrap();
    rail.inner
        .simulate_receive(initial.payment.payment_id)
        .await
        .unwrap();
    s.tick().await.unwrap();
    let abandoned = repo.claim(Duration::from_secs(30)).await.unwrap().unwrap();
    assert_eq!(abandoned.trade.phase, PurchasePhase::Settling);
    rail.settle(initial.payment.payment_id).await.unwrap();
    // Process dies before observe; durable phase remains settling.
    drop(s);
    sqlx::query("UPDATE trade_workflows SET lease_until=clock_timestamp()-interval '1 second'")
        .execute(&db.pool)
        .await
        .unwrap();
    let resumed = service(repo, rail.clone());
    resumed.tick().await.unwrap();
    resumed.tick().await.unwrap();
    assert_eq!(phase(&resumed, p).await, PurchasePhase::Completed);
    assert_eq!(
        rail.inner
            .invoice(initial.payment.payment_id)
            .await
            .unwrap()
            .status,
        InvoiceStatus::Settled
    );
    db.finish().await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL; payments are simulated"]
async fn mismatched_invoice_cannot_authorize_settlement() {
    let db = Database::new().await;
    let (repo, rail, s, listing, p, _) = fixture(&db).await;
    s.purchase(p).await.unwrap();
    let work = repo.claim(Duration::from_secs(30)).await.unwrap().unwrap();
    let mut invoice = rail
        .create_invoice(work.trade.payment.clone())
        .await
        .unwrap();
    invoice.request.amount_shannons = 1.try_into().unwrap();
    invoice.status = InvoiceStatus::Settled;
    assert_eq!(
        repo.observe(&work, invoice, Duration::ZERO).await,
        Err(PortError::Conflict)
    );
    assert_eq!(phase(&s, p).await, PurchasePhase::CreatingInvoice);
    assert_eq!(
        db.store()
            .get(listing.entitlement_id)
            .await
            .unwrap()
            .owner_id,
        listing.seller_id
    );
    db.finish().await;
}
impl Database {
    async fn new() -> Self {
        let url = std::env::var("TEST_DATABASE_URL")
            .expect("set TEST_DATABASE_URL to a disposable PostgreSQL database");
        let admin = PgPoolOptions::new()
            .max_connections(1)
            .connect(&url)
            .await
            .unwrap();
        let schema = format!("adapter_test_{}", Uuid::new_v4().simple());
        sqlx::query(&format!("CREATE SCHEMA {schema}"))
            .execute(&admin)
            .await
            .unwrap();
        let search_path = format!("SET search_path TO {schema}");
        let pool = PgPoolOptions::new()
            .max_connections(8)
            .after_connect(move |connection, _| {
                let statement = search_path.clone();
                Box::pin(async move {
                    sqlx::query(&statement).execute(connection).await?;
                    Ok(())
                })
            })
            .connect(&url)
            .await
            .unwrap();
        sqlx::migrate!("src/db/migrations")
            .run(&pool)
            .await
            .unwrap();
        // Re-running the migration runner must be safe.
        sqlx::migrate!("src/db/migrations")
            .run(&pool)
            .await
            .unwrap();
        Self {
            pool,
            admin,
            schema,
        }
    }
    fn store(&self) -> PostgresStore {
        PostgresStore::new(self.pool.clone())
    }
    async fn finish(self) {
        self.pool.close().await;
        sqlx::query(&format!("DROP SCHEMA {} CASCADE", self.schema))
            .execute(&self.admin)
            .await
            .unwrap();
        self.admin.close().await;
    }
}
