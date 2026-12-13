//! Real PostgreSQL tests. Run explicitly with TEST_DATABASE_URL set to a
//! disposable database. Each test uses and removes its own isolated schema.
use server::{
    adapters::postgres::PostgresStore,
    domain::{EntitlementId, EntitlementStatus, TradeId},
    ports::*,
};
use sqlx::{PgPool, postgres::PgPoolOptions};
use uuid::Uuid;

struct Database {
    pool: PgPool,
    admin: PgPool,
    schema: String,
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
fn request() -> Reservation {
    Reservation {
        entitlement_id: EntitlementId(Uuid::new_v4()),
        trade_id: TradeId(Uuid::new_v4()),
        seller_id: Uuid::new_v4(),
        buyer_id: Uuid::new_v4(),
    }
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL via TEST_DATABASE_URL"]
async fn purchase_persists_and_rotates_credentials_once() {
    let db = Database::new().await;
    let store = db.store();
    let r = request();
    let seller = store
        .create_available(r.entitlement_id, r.seller_id)
        .await
        .unwrap();
    assert_eq!(
        store
            .create_available(r.entitlement_id, r.seller_id)
            .await
            .unwrap(),
        seller
    );
    store.reserve(r).await.unwrap();
    assert_eq!(
        store.redeem(seller.id, r.seller_id).await,
        Err(PortError::Conflict)
    );
    let buyer = store.complete_transfer(r).await.unwrap();
    drop(store);
    // New adapter instance reads persisted state and durable retry result.
    let store = db.store();
    assert_eq!(store.complete_transfer(r).await.unwrap(), buyer);
    assert_eq!(
        store.get(r.entitlement_id).await.unwrap().owner_id,
        r.buyer_id
    );
    assert!(!store.credential(seller.id).await.unwrap().active);
    assert_eq!(
        store.redeem(seller.id, r.seller_id).await,
        Err(PortError::Conflict)
    );
    assert_eq!(
        store.redeem(buyer.id, r.seller_id).await,
        Err(PortError::Forbidden)
    );
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM outbox_events")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
    store.redeem(buyer.id, r.buyer_id).await.unwrap();
    assert_eq!(
        store.redeem(buyer.id, r.buyer_id).await,
        Err(PortError::Conflict)
    );
    assert_eq!(store.complete_transfer(r).await.unwrap(), buyer);
    assert!(!store.credential(buyer.id).await.unwrap().active);
    assert_eq!(
        store.get(r.entitlement_id).await.unwrap().status,
        EntitlementStatus::Redeemed
    );
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM redemptions")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
    db.finish().await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL via TEST_DATABASE_URL"]
async fn competing_reservations_and_completion_retries() {
    let db = Database::new().await;
    let store = db.store();
    let a = request();
    store
        .create_available(a.entitlement_id, a.seller_id)
        .await
        .unwrap();
    let b = Reservation {
        trade_id: TradeId(Uuid::new_v4()),
        buyer_id: Uuid::new_v4(),
        ..a
    };
    let (first, second) = tokio::join!(store.reserve(a), store.reserve(b));
    let winner = match (first, second) {
        (Ok(_), Err(PortError::Conflict)) => a,
        (Err(PortError::Conflict), Ok(_)) => b,
        unexpected => panic!("expected one successful reservation: {unexpected:?}"),
    };
    let loser = if winner == a { b } else { a };
    assert_eq!(store.release(loser).await, Err(PortError::Conflict));
    let (first, second) = tokio::join!(
        store.complete_transfer(winner),
        store.complete_transfer(winner)
    );
    assert_eq!(first.unwrap(), second.unwrap());
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM credentials WHERE active")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
    db.finish().await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL via TEST_DATABASE_URL"]
async fn stale_release_does_not_release_a_new_reservation() {
    let db = Database::new().await;
    let store = db.store();
    let r = request();
    store
        .create_available(r.entitlement_id, r.seller_id)
        .await
        .unwrap();
    assert_eq!(
        store
            .reserve(Reservation {
                seller_id: Uuid::new_v4(),
                ..r
            })
            .await,
        Err(PortError::Forbidden)
    );
    assert_eq!(
        store
            .reserve(Reservation {
                buyer_id: r.seller_id,
                ..r
            })
            .await,
        Err(PortError::Forbidden)
    );
    store.reserve(r).await.unwrap();
    store.release(r).await.unwrap();
    assert_eq!(store.reserve(r).await, Err(PortError::Conflict));
    let next = Reservation {
        trade_id: TradeId(Uuid::new_v4()),
        ..r
    };
    store.reserve(next).await.unwrap();
    store.release(r).await.unwrap();
    assert_eq!(
        store.get(r.entitlement_id).await.unwrap().reservation,
        Some(next)
    );
    assert_eq!(store.complete_transfer(r).await, Err(PortError::Conflict));
    assert_eq!(
        store
            .release(Reservation {
                buyer_id: Uuid::new_v4(),
                ..r
            })
            .await,
        Err(PortError::Conflict)
    );
    db.finish().await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL via TEST_DATABASE_URL"]
async fn trade_id_cannot_be_reused_for_another_entitlement() {
    let db = Database::new().await;
    let store = db.store();
    let a = request();
    let b = Reservation {
        entitlement_id: EntitlementId(Uuid::new_v4()),
        ..a
    };
    store
        .create_available(a.entitlement_id, a.seller_id)
        .await
        .unwrap();
    store
        .create_available(b.entitlement_id, b.seller_id)
        .await
        .unwrap();
    let (first, second) = tokio::join!(store.reserve(a), store.reserve(b));
    assert!(matches!(
        (first, second),
        (Ok(_), Err(PortError::Conflict)) | (Err(PortError::Conflict), Ok(_))
    ));
    let count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM entitlements WHERE status = 'reserved'")
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(count, 1);
    db.finish().await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL via TEST_DATABASE_URL"]
async fn outbox_failure_rolls_back_entire_transfer() {
    let db = Database::new().await;
    let store = db.store();
    let r = request();
    let seller = store
        .create_available(r.entitlement_id, r.seller_id)
        .await
        .unwrap();
    store.reserve(r).await.unwrap();
    // Force failure at the LAST write, after owner and credentials were updated.
    sqlx::query("ALTER TABLE outbox_events ADD CONSTRAINT injected_failure CHECK (false)")
        .execute(&db.pool)
        .await
        .unwrap();
    assert_eq!(
        store.complete_transfer(r).await,
        Err(PortError::Unavailable)
    );
    assert_eq!(
        store.get(r.entitlement_id).await.unwrap().owner_id,
        r.seller_id
    );
    assert_eq!(
        store.get(r.entitlement_id).await.unwrap().reservation,
        Some(r)
    );
    assert!(store.credential(seller.id).await.unwrap().active);
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM credentials")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
    sqlx::query("ALTER TABLE outbox_events DROP CONSTRAINT injected_failure")
        .execute(&db.pool)
        .await
        .unwrap();
    store.complete_transfer(r).await.unwrap();
    db.finish().await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL via TEST_DATABASE_URL"]
async fn redemption_racing_reservation_has_one_winner() {
    let db = Database::new().await;
    let store = db.store();
    let r = request();
    let credential = store
        .create_available(r.entitlement_id, r.seller_id)
        .await
        .unwrap();
    let (reserve, redeem) =
        tokio::join!(store.reserve(r), store.redeem(credential.id, r.seller_id));
    assert!(matches!(
        (reserve, redeem),
        (Ok(_), Err(PortError::Conflict)) | (Err(PortError::Conflict), Ok(()))
    ));
    db.finish().await;
}
