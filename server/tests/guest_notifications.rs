//! PostgreSQL integration coverage for guest notification migration, saves, and cleanup.
use chrono::{Duration, Utc};
use serde_json::json;
use server::{
    adapters::{
        postgres_guest::PostgresGuestSessionStore,
        postgres_notifications::PostgresNotificationStore,
    },
    guest::GuestSessionService,
    notifications::{NotificationDraft, NotificationRecipient, NotificationService},
};
use sha2::{Digest, Sha256};
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::sync::Arc;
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
        let schema = format!("guest_notifications_test_{}", Uuid::new_v4().simple());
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
        Self {
            pool,
            admin,
            schema,
        }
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

fn token_hash(secret: &str) -> String {
    hex::encode(Sha256::digest(secret.as_bytes()))
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL via TEST_DATABASE_URL"]
async fn guest_saves_are_verified_and_notifications_migrate_idempotently() {
    let db = Database::new().await;
    let user = Uuid::new_v4();
    let other = Uuid::new_v4();
    for (id, email) in [
        (user, "guest-link@example.com"),
        (other, "other@example.com"),
    ] {
        sqlx::query("INSERT INTO users (id,email,password_hash) VALUES ($1,$2,$3)")
            .bind(id)
            .bind(email)
            .bind("test-hash")
            .execute(&db.pool)
            .await
            .unwrap();
    }
    let guest_id = Uuid::new_v4();
    let secret = "a".repeat(64);
    sqlx::query("INSERT INTO guest_sessions (id,token_hash,expires_at) VALUES ($1,$2,$3)")
        .bind(guest_id)
        .bind(token_hash(&secret))
        .bind(Utc::now() + Duration::hours(1))
        .execute(&db.pool)
        .await
        .unwrap();
    let service =
        NotificationService::new(Arc::new(PostgresNotificationStore::new(db.pool.clone())));
    let payment = service
        .publish(NotificationDraft {
            recipient: NotificationRecipient::Guest(guest_id),
            kind: "payment_required".into(),
            title: "Payment ready".into(),
            body: "Pay now".into(),
            data: json!({}),
            trade_id: None,
            dedupe_key: None,
        })
        .await
        .unwrap();
    let other_notification = service
        .publish(NotificationDraft {
            recipient: NotificationRecipient::Account(other),
            kind: "offer_match".into(),
            title: "Other".into(),
            body: "Not yours".into(),
            data: json!({}),
            trade_id: None,
            dedupe_key: None,
        })
        .await
        .unwrap();
    let sync = service
        .sync_saved(
            NotificationRecipient::Guest(guest_id),
            vec![payment.id, other_notification.id, payment.id],
        )
        .await
        .unwrap();
    assert_eq!(sync.saved.len(), 1);
    assert_eq!(sync.rejected_ids, vec![other_notification.id]);
    assert!(sync.saved[0].saved);

    let guests = GuestSessionService::new(
        Arc::new(PostgresGuestSessionStore::new(db.pool.clone())),
        Duration::days(7),
    )
    .unwrap();
    let first = guests.link_to_account(&secret, user).await.unwrap();
    assert_eq!(first.session_id, guest_id);
    assert_eq!(first.migrated_notifications, 1);
    let second = guests.link_to_account(&secret, user).await.unwrap();
    assert_eq!(second.migrated_notifications, 0);
    service
        .publish(NotificationDraft {
            recipient: NotificationRecipient::Guest(guest_id),
            kind: "payment_received".into(),
            title: "Payment received".into(),
            body: "Received after link".into(),
            data: json!({}),
            trade_id: None,
            dedupe_key: Some("post-link-notification".into()),
        })
        .await
        .unwrap();
    let account_page = service
        .list(NotificationRecipient::Account(user), None, 20)
        .await
        .unwrap();
    assert_eq!(account_page.items.len(), 2);
    assert!(
        account_page
            .items
            .iter()
            .find(|item| item.id == payment.id)
            .is_some_and(|item| item.saved)
    );
    assert_eq!(
        service
            .list(NotificationRecipient::Guest(guest_id), None, 20)
            .await
            .unwrap()
            .items
            .len(),
        0
    );
    db.finish().await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL via TEST_DATABASE_URL"]
async fn cleanup_never_removes_a_pinned_guest_session() {
    let db = Database::new().await;
    let pinned = Uuid::new_v4();
    sqlx::query("INSERT INTO guest_sessions (id,token_hash,expires_at,active_transaction_count) VALUES ($1,$2,$3,1)")
        .bind(pinned)
        .bind("b".repeat(64))
        .bind(Utc::now() - Duration::hours(1))
        .execute(&db.pool)
        .await
        .unwrap();
    let guests = GuestSessionService::new(
        Arc::new(PostgresGuestSessionStore::new(db.pool.clone())),
        Duration::days(7),
    )
    .unwrap();
    guests.cleanup().await.unwrap();
    assert!(
        sqlx::query_scalar::<_, bool>("SELECT EXISTS (SELECT 1 FROM guest_sessions WHERE id=$1)")
            .bind(pinned)
            .fetch_one(&db.pool)
            .await
            .unwrap()
    );
    sqlx::query("UPDATE guest_sessions SET active_transaction_count=0 WHERE id=$1")
        .bind(pinned)
        .execute(&db.pool)
        .await
        .unwrap();
    guests.cleanup().await.unwrap();
    assert!(
        !sqlx::query_scalar::<_, bool>("SELECT EXISTS (SELECT 1 FROM guest_sessions WHERE id=$1)")
            .bind(pinned)
            .fetch_one(&db.pool)
            .await
            .unwrap()
    );
    db.finish().await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL via TEST_DATABASE_URL"]
async fn checkout_activity_is_idempotent_and_pinned_sessions_cannot_revoke() {
    let db = Database::new().await;
    let guest_id = Uuid::new_v4();
    let secret = "c".repeat(64);
    sqlx::query("INSERT INTO guest_sessions (id,token_hash,expires_at,active_transaction_count) VALUES ($1,$2,$3,1)")
        .bind(guest_id)
        .bind(token_hash(&secret))
        .bind(Utc::now() + Duration::hours(1))
        .execute(&db.pool)
        .await
        .unwrap();
    let guests = GuestSessionService::new(
        Arc::new(PostgresGuestSessionStore::new(db.pool.clone())),
        Duration::days(7),
    )
    .unwrap();
    let trade_id = Uuid::new_v4();
    guests
        .record_trade_activity(
            guest_id,
            trade_id,
            server::guest::GuestActivity::CheckoutStarted,
        )
        .await
        .unwrap();
    guests
        .record_trade_activity(
            guest_id,
            trade_id,
            server::guest::GuestActivity::CheckoutStarted,
        )
        .await
        .unwrap();
    let activity_count: i64 =
        sqlx::query_scalar("SELECT activity_count FROM guest_sessions WHERE id=$1")
            .bind(guest_id)
            .fetch_one(&db.pool)
            .await
            .unwrap();
    assert_eq!(activity_count, 1);
    assert!(matches!(
        guests.revoke(&secret).await,
        Err(server::guest::GuestError::ActiveTransaction)
    ));
    sqlx::query("UPDATE guest_sessions SET active_transaction_count=0 WHERE id=$1")
        .bind(guest_id)
        .execute(&db.pool)
        .await
        .unwrap();
    guests.revoke(&secret).await.unwrap();
    db.finish().await;
}
