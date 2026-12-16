//! PostgreSQL integration coverage for the pseudonymous guest-session store.
use chrono::{Duration, Utc};
use server::{
    adapters::postgres_guest::PostgresGuestSessionStore,
    guest::{GuestSessionService, GuestSessionStore},
};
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
        let schema = format!("guest_sessions_test_{}", Uuid::new_v4().simple());
        sqlx::query(&format!("CREATE SCHEMA {schema}"))
            .execute(&admin)
            .await
            .unwrap();
        let search_path = format!("SET search_path TO {schema}");
        let pool = PgPoolOptions::new()
            .max_connections(4)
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

#[tokio::test]
#[ignore = "requires disposable PostgreSQL via TEST_DATABASE_URL"]
async fn guest_secret_resolves_until_revoked_and_is_not_stored_raw() {
    let db = Database::new().await;
    let service = GuestSessionService::new(
        Arc::new(PostgresGuestSessionStore::new(db.pool.clone())),
        Duration::hours(1),
    )
    .unwrap();
    let (session, secret) = service.create().await.unwrap();
    assert_eq!(secret.len(), 64);
    assert_eq!(service.resolve(&secret).await.unwrap().id, session.id);
    let stored: String = sqlx::query_scalar("SELECT token_hash FROM guest_sessions WHERE id=$1")
        .bind(session.id)
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_ne!(stored, secret);
    assert_eq!(stored.len(), 64);
    service.revoke(&secret).await.unwrap();
    assert!(service.resolve(&secret).await.is_err());
    db.finish().await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL via TEST_DATABASE_URL"]
async fn pinned_guest_session_resolves_with_a_finite_expiry() {
    let db = Database::new().await;
    let store = PostgresGuestSessionStore::new(db.pool.clone());
    let service = GuestSessionService::new(Arc::new(store), Duration::hours(1)).unwrap();
    let (session, secret) = service.create().await.unwrap();
    let store = PostgresGuestSessionStore::new(db.pool.clone());
    store.pin_transaction(session.id).await.unwrap();
    let resolved = service.resolve(&secret).await.unwrap();
    assert_eq!(resolved.id, session.id);
    assert!(resolved.expires_at < Utc::now() + chrono::Duration::days(366 * 101));
    store.unpin_transaction(session.id).await.unwrap();
    db.finish().await;
}
