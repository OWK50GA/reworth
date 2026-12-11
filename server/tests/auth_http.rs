//! Authentication HTTP contract tests with real PostgreSQL. No Redis required:
//! this mounts the exact auth router used by build_app, without outer middleware.
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use serde_json::{Value, json};
use server::{
    adapters::postgres_accounts::PostgresAccountStore, auth::AuthService, handlers::auth::router,
};
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::sync::Arc;
use tower::ServiceExt;
use uuid::Uuid;
const KEY: &[u8] = b"test-only-32-byte-secret-for-auth-tests";
const PASSWORD: &str = "a sufficiently long password";

struct Database {
    pool: PgPool,
    admin: PgPool,
    schema: String,
}

fn app(db: &Database) -> Router {
    router(Arc::new(
        AuthService::new(Arc::new(PostgresAccountStore::new(db.pool.clone())), KEY).unwrap(),
    ))
}
async fn send(
    app: &Router,
    path: &str,
    body: Option<Value>,
    token: Option<&str>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder()
        .method(if body.is_some() { "POST" } else { "GET" })
        .uri(path);
    if let Some(token) = token {
        builder = builder.header("authorization", format!("Bearer {token}"));
    }
    let body = if let Some(body) = body {
        builder = builder.header("content-type", "application/json");
        Body::from(body.to_string())
    } else {
        Body::empty()
    };
    let response = app
        .clone()
        .oneshot(builder.body(body).unwrap())
        .await
        .unwrap();
    let status = response.status();
    if status.is_success() {
        assert_eq!(response.headers().get("cache-control").unwrap(), "no-store");
    }
    if status == StatusCode::UNAUTHORIZED {
        assert_eq!(
            response.headers().get("www-authenticate").unwrap(),
            "Bearer"
        );
    }
    let bytes = to_bytes(response.into_body(), 8192).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}
async fn register(app: &Router) -> Value {
    let (status, body) = send(
        app,
        "/v1/auth/register",
        Some(json!({"email":" Alice@Example.com ","password":PASSWORD})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL via TEST_DATABASE_URL"]
async fn register_login_and_protected_identity_never_expose_password_hashes() {
    let db = Database::new().await;
    let app = app(&db);
    let registered = register(&app).await;
    assert_eq!(registered["user"]["email"], "alice@example.com");
    assert_eq!(registered["expires_in"], 900);
    assert_eq!(registered["token_type"], "Bearer");
    assert!(registered["user"].get("password_hash").is_none());
    let hash: String = sqlx::query_scalar("SELECT password_hash FROM users")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert!(hash.starts_with("$argon2id$"));
    assert_ne!(hash, PASSWORD);
    let (status, user) = send(&app, "/v1/me", None, registered["access_token"].as_str()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(user, registered["user"]);
    let (status, login) = send(
        &app,
        "/v1/auth/login",
        Some(json!({"email":"ALICE@example.com","password":PASSWORD})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(login["user"], user);
    db.finish().await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL via TEST_DATABASE_URL"]
async fn concurrent_duplicate_email_registration_creates_one_account() {
    let db = Database::new().await;
    let app = app(&db);
    let (a, b) = tokio::join!(
        send(
            &app,
            "/v1/auth/register",
            Some(json!({"email":"alice@example.com","password":PASSWORD})),
            None
        ),
        send(
            &app,
            "/v1/auth/register",
            Some(json!({"email":" ALICE@EXAMPLE.COM ","password":PASSWORD})),
            None
        )
    );
    assert!(matches!(
        (a.0, b.0),
        (StatusCode::CREATED, StatusCode::CONFLICT) | (StatusCode::CONFLICT, StatusCode::CREATED)
    ));
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
    db.finish().await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL via TEST_DATABASE_URL"]
async fn wrong_unknown_and_disabled_credentials_are_rejected_consistently() {
    let db = Database::new().await;
    let app = app(&db);
    let registered = register(&app).await;
    let wrong = send(
        &app,
        "/v1/auth/login",
        Some(json!({"email":"alice@example.com","password":"definitely the wrong password"})),
        None,
    )
    .await;
    let missing = send(
        &app,
        "/v1/auth/login",
        Some(json!({"email":"nobody@example.com","password":PASSWORD})),
        None,
    )
    .await;
    assert_eq!(wrong, missing);
    assert_eq!(wrong.0, StatusCode::UNAUTHORIZED);
    sqlx::query("UPDATE users SET enabled=false")
        .execute(&db.pool)
        .await
        .unwrap();
    let disabled = send(
        &app,
        "/v1/auth/login",
        Some(json!({"email":"alice@example.com","password":PASSWORD})),
        None,
    )
    .await;
    assert_eq!(disabled, wrong);
    assert_eq!(
        send(&app, "/v1/me", None, registered["access_token"].as_str())
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    sqlx::query("DELETE FROM users")
        .execute(&db.pool)
        .await
        .unwrap();
    assert_eq!(
        send(&app, "/v1/me", None, registered["access_token"].as_str())
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    db.finish().await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL via TEST_DATABASE_URL"]
async fn invalid_input_and_extra_identity_fields_are_rejected() {
    let db = Database::new().await;
    let app = app(&db);
    for body in [
        json!({"email":"not-an-email","password":PASSWORD}),
        json!({"email":"a@example.com","password":"short"}),
        json!({"email":"a@example.com","password":"x".repeat(129)}),
    ] {
        assert_eq!(
            send(&app, "/v1/auth/register", Some(body), None).await.0,
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
    assert_eq!(
        send(
            &app,
            "/v1/auth/register",
            Some(json!({"email":"a@example.com","password":PASSWORD,"role":"admin"})),
            None
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        send(
            &app,
            "/v1/auth/register",
            Some(json!({"email":"x".repeat(9000),"password":PASSWORD})),
            None
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(count, 0);
    db.finish().await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL via TEST_DATABASE_URL"]
async fn jwt_signature_algorithm_expiry_and_claims_are_enforced() {
    let db = Database::new().await;
    let app = app(&db);
    let registered = register(&app).await;
    let now = jsonwebtoken::get_current_timestamp();
    let base = json!({"sub":registered["user"]["id"],"iss":"reworth","aud":"reworth-api","iat":now,"nbf":now,"exp":now+900,"token_use":"access"});
    let mut variants = Vec::new();
    for (field, value) in [
        ("exp", json!(now - 1)),
        ("nbf", json!(now + 600)),
        ("iat", json!(now + 600)),
        ("iss", json!("other")),
        ("aud", json!("other")),
        ("token_use", json!("refresh")),
        ("sub", json!("not-a-uuid")),
    ] {
        let mut claims = base.clone();
        claims[field] = value;
        variants.push((claims, jsonwebtoken::Algorithm::HS256, KEY));
    }
    let mut no_exp = base.clone();
    no_exp.as_object_mut().unwrap().remove("exp");
    variants.push((no_exp, jsonwebtoken::Algorithm::HS256, KEY));
    variants.push((base.clone(), jsonwebtoken::Algorithm::HS384, KEY));
    variants.push((
        base,
        jsonwebtoken::Algorithm::HS256,
        b"another-secret-at-least-32-bytes-long",
    ));
    for (claims, algorithm, key) in variants {
        let token = jsonwebtoken::encode(
            &jsonwebtoken::Header::new(algorithm),
            &claims,
            &jsonwebtoken::EncodingKey::from_secret(key),
        )
        .unwrap();
        assert_eq!(
            send(&app, "/v1/me", None, Some(&token)).await.0,
            StatusCode::UNAUTHORIZED
        );
    }
    assert_eq!(
        send(&app, "/v1/me", None, None).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        send(&app, "/v1/me", None, Some("invalid.token")).await.0,
        StatusCode::UNAUTHORIZED
    );
    let token = registered["access_token"].as_str().unwrap();
    let request = Request::builder()
        .uri("/v1/me")
        .header("authorization", format!("Bearer {token}"))
        .header("authorization", format!("Bearer {token}"))
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        app.clone().oneshot(request).await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
    db.finish().await;
}

#[tokio::test]
async fn short_signing_key_is_rejected_and_openapi_documents_routes() {
    let pool = PgPoolOptions::new()
        .connect_lazy("postgresql://localhost/unused")
        .unwrap();
    assert!(AuthService::new(Arc::new(PostgresAccountStore::new(pool)), b"short").is_err());
    use utoipa::OpenApi;
    let schema = serde_json::to_value(server::openapi::ApiDoc::openapi()).unwrap();
    for path in ["/v1/auth/register", "/v1/auth/login", "/v1/me"] {
        assert!(schema["paths"].get(path).is_some());
    }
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
    async fn finish(self) {
        self.pool.close().await;
        sqlx::query(&format!("DROP SCHEMA {} CASCADE", self.schema))
            .execute(&self.admin)
            .await
            .unwrap();
        self.admin.close().await;
    }
}
