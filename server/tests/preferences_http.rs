//! Onboarding and preference HTTP contracts with a real disposable PostgreSQL schema.
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use serde_json::{Value, json};
use server::{
    adapters::{
        postgres_accounts::PostgresAccountStore, postgres_preferences::PostgresPreferencesStore,
    },
    auth::AuthService,
    handlers::preferences::{PreferencesState, router},
    preferences::PreferencesService,
};
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::sync::Arc;
use tower::ServiceExt;
use uuid::Uuid;

const KEY: &[u8] = b"test-only-32-byte-secret-for-auth-tests";

struct Database {
    pool: PgPool,
    admin: PgPool,
    schema: String,
    cleanup_on_drop: bool,
}

async fn drop_schema(admin: &PgPool, schema: &str) -> Result<(), sqlx::Error> {
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(admin)
        .await
        .map(|_| ())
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
        let schema = format!("preferences_test_{}", Uuid::new_v4().simple());
        sqlx::query(&format!("CREATE SCHEMA {schema}"))
            .execute(&admin)
            .await
            .unwrap();
        let search_path = format!("SET search_path TO {schema}");
        let pool = match PgPoolOptions::new()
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
        {
            Ok(pool) => pool,
            Err(error) => {
                if let Err(cleanup_error) = drop_schema(&admin, &schema).await {
                    eprintln!("failed to clean up {schema}: {cleanup_error}");
                }
                panic!("failed to connect test pool: {error}");
            }
        };
        if let Err(error) = sqlx::migrate!("src/db/migrations").run(&pool).await {
            pool.close().await;
            if let Err(cleanup_error) = drop_schema(&admin, &schema).await {
                eprintln!("failed to clean up {schema}: {cleanup_error}");
            }
            panic!("failed to migrate test schema: {error}");
        }
        Self {
            pool,
            admin,
            schema,
            cleanup_on_drop: true,
        }
    }
    async fn finish(mut self) {
        self.cleanup_on_drop = false;
        self.pool.close().await;
        drop_schema(&self.admin, &self.schema).await.unwrap();
        self.admin.close().await;
    }
}

impl Drop for Database {
    fn drop(&mut self) {
        if !self.cleanup_on_drop {
            return;
        }
        let pool = self.pool.clone();
        let admin = self.admin.clone();
        let schema = self.schema.clone();
        std::thread::spawn(move || {
            let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                return;
            };
            runtime.block_on(async move {
                pool.close().await;
                let _ = drop_schema(&admin, &schema).await;
                admin.close().await;
            });
        });
    }
}

async fn send(
    app: &Router,
    method: &str,
    path: &str,
    token: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut request = Request::builder()
        .method(method)
        .uri(path)
        .header("authorization", format!("Bearer {token}"));
    let body = match body {
        Some(value) => {
            request = request.header("content-type", "application/json");
            Body::from(value.to_string())
        }
        None => Body::empty(),
    };
    let response = app
        .clone()
        .oneshot(request.body(body).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 16 * 1024).await.unwrap();
    let value = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap()
    };
    (status, value)
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL via TEST_DATABASE_URL"]
async fn onboarding_and_preferences_round_trip_and_validate_input() {
    let db = Database::new().await;
    let auth = Arc::new(
        AuthService::new(Arc::new(PostgresAccountStore::new(db.pool.clone())), KEY).unwrap(),
    );
    let session = auth
        .register(
            "preferences@example.com".into(),
            "a sufficiently long password".into(),
        )
        .await
        .unwrap();
    let service = Arc::new(PreferencesService::new(Arc::new(
        PostgresPreferencesStore::new(db.pool.clone()),
    )));
    let app = router(PreferencesState { auth, service });

    let (status, onboarding) = send(
        &app,
        "GET",
        "/v1/me/onboarding",
        &session.access_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(onboarding["status"], "not_started");
    assert_eq!(onboarding["version"], 1);

    let (status, saved) = send(
        &app,
        "PUT",
        "/v1/me/onboarding",
        &session.access_token,
        Some(json!({"version":1,"status":"skipped"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(saved["status"], "skipped");
    assert!(saved["skipped_at"].is_string());

    let preferences = json!({"city":"Lagos","timezone":"Africa/Lagos","currency":"NGN","categories":["fitness"],"merchant_ids":[],"minimum_price":"0","maximum_price":"500000","availability_alerts_enabled":true,"push_alerts_enabled":true,"email_alerts_enabled":false,"quiet_hours_start":"22:00","quiet_hours_end":"07:00"});
    let (status, saved) = send(
        &app,
        "PUT",
        "/v1/me/preferences",
        &session.access_token,
        Some(preferences),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(saved["currency"], "NGN");
    assert_eq!(saved["quiet_hours_start"], "22:00");

    let (status, loaded) = send(
        &app,
        "GET",
        "/v1/me/preferences",
        &session.access_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(loaded["categories"], json!(["fitness"]));

    let (status, error) = send(&app, "PUT", "/v1/me/preferences", &session.access_token, Some(json!({"city":null,"timezone":null,"currency":"usd","categories":[],"merchant_ids":[],"minimum_price":null,"maximum_price":null,"availability_alerts_enabled":true,"push_alerts_enabled":false,"email_alerts_enabled":false,"quiet_hours_start":null,"quiet_hours_end":null}))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error["status"], "422");

    let search = json!({"name":"Lagos fitness","city":"Lagos","currency":"NGN","categories":["fitness"],"merchant_ids":[],"minimum_price":"0","maximum_price":"500000","availability_only":true,"enabled":true});
    let (status, created) = send(
        &app,
        "POST",
        "/v1/me/saved-searches",
        &session.access_token,
        Some(search),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let search_id = created["id"].as_str().unwrap();
    let (status, searches) = send(
        &app,
        "GET",
        "/v1/me/saved-searches",
        &session.access_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(searches.as_array().unwrap().len(), 1);
    let (status, _) = send(&app, "PUT", &format!("/v1/me/saved-searches/{search_id}"), &session.access_token, Some(json!({"name":"Disabled fitness","city":"Lagos","currency":"NGN","categories":["fitness"],"merchant_ids":[],"minimum_price":"0","maximum_price":"500000","availability_only":true,"enabled":false}))).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = send(
        &app,
        "DELETE",
        &format!("/v1/me/saved-searches/{search_id}"),
        &session.access_token,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    db.finish().await;
}

#[tokio::test]
async fn openapi_documents_preferences_routes() {
    use utoipa::OpenApi;
    let schema = serde_json::to_value(server::openapi::ApiDoc::openapi()).unwrap();
    for path in ["/v1/me/onboarding", "/v1/me/preferences"] {
        assert!(schema["paths"].get(path).is_some(), "missing {path}");
    }
}
