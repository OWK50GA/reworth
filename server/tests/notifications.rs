//! PostgreSQL integration coverage for the in-app notification inbox.
use serde_json::json;
use server::{
    adapters::postgres_notifications::PostgresNotificationStore,
    notifications::{NotificationDraft, NotificationRecipient, NotificationService},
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
        let schema = format!("notifications_test_{}", Uuid::new_v4().simple());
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

#[tokio::test]
#[ignore = "requires disposable PostgreSQL via TEST_DATABASE_URL"]
async fn inbox_lists_and_marks_only_the_authenticated_users_notifications() {
    let db = Database::new().await;
    let user = Uuid::new_v4();
    let other = Uuid::new_v4();
    for (id, email) in [(user, "inbox@example.com"), (other, "other@example.com")] {
        sqlx::query("INSERT INTO users (id,email,password_hash) VALUES ($1,$2,$3)")
            .bind(id)
            .bind(email)
            .bind("test-hash")
            .execute(&db.pool)
            .await
            .unwrap();
    }
    let service = Arc::new(NotificationService::new(Arc::new(
        PostgresNotificationStore::new(db.pool.clone()),
    )));
    let first = service
        .publish(NotificationDraft {
            recipient: NotificationRecipient::Account(user),
            kind: "offer_match".into(),
            title: "New Offer".into(),
            body: "A saved search matched".into(),
            data: json!({"listing_id":Uuid::new_v4()}),
            trade_id: None,
            dedupe_key: None,
        })
        .await
        .unwrap();
    service
        .publish(NotificationDraft {
            recipient: NotificationRecipient::Account(user),
            kind: "trade_completed".into(),
            title: "Trade complete".into(),
            body: "Your Pass is ready".into(),
            data: json!({}),
            trade_id: None,
            dedupe_key: None,
        })
        .await
        .unwrap();
    service
        .publish(NotificationDraft {
            recipient: NotificationRecipient::Account(other),
            kind: "offer_match".into(),
            title: "Other".into(),
            body: "Private".into(),
            data: json!({}),
            trade_id: None,
            dedupe_key: None,
        })
        .await
        .unwrap();
    let page = service
        .list(NotificationRecipient::Account(user), None, 20)
        .await
        .unwrap();
    assert_eq!(page.items.len(), 2);
    assert_eq!(page.unread_count, 2);
    service
        .mark_read(NotificationRecipient::Account(user), first.id)
        .await
        .unwrap();
    assert_eq!(
        service
            .list(NotificationRecipient::Account(user), None, 20)
            .await
            .unwrap()
            .unread_count,
        1
    );
    assert_eq!(
        service
            .mark_all_read(NotificationRecipient::Account(user))
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        service
            .list(NotificationRecipient::Account(user), None, 20)
            .await
            .unwrap()
            .unread_count,
        0
    );
    assert!(matches!(
        service
            .mark_read(NotificationRecipient::Account(user), Uuid::new_v4())
            .await,
        Err(server::notifications::NotificationError::NotFound)
    ));
    db.finish().await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL via TEST_DATABASE_URL"]
async fn duplicate_dedupe_key_returns_existing_notification() {
    let db = Database::new().await;
    let user = Uuid::new_v4();
    sqlx::query("INSERT INTO users (id,email,password_hash) VALUES ($1,$2,$3)")
        .bind(user)
        .bind("dedupe@example.com")
        .bind("test-hash")
        .execute(&db.pool)
        .await
        .unwrap();
    let service =
        NotificationService::new(Arc::new(PostgresNotificationStore::new(db.pool.clone())));
    let draft = || NotificationDraft {
        recipient: NotificationRecipient::Account(user),
        kind: "trade_completed".into(),
        title: "Checkout complete".into(),
        body: "Your Pass is ready".into(),
        data: json!({}),
        trade_id: None,
        dedupe_key: Some("trade:dedupe-test:completed".into()),
    };
    let first = service.publish(draft()).await.unwrap();
    let second = service.publish(draft()).await.unwrap();
    assert_eq!(first.id, second.id);
    assert_eq!(
        service
            .list(NotificationRecipient::Account(user), None, 20)
            .await
            .unwrap()
            .items
            .len(),
        1
    );
    db.finish().await;
}
