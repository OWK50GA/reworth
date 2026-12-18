//! Real PostgreSQL/auth HTTP contracts; payments use an explicit in-memory test rail.
use async_trait::async_trait;
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use chrono::Utc;
use serde_json::{Value, json};
use server::{
    adapters::{
        memory::MemoryPaymentRail, postgres::PostgresStore,
        postgres_accounts::PostgresAccountStore, postgres_guest::PostgresGuestSessionStore,
        postgres_marketplace::PostgresMarketplaceRead,
        postgres_offer_metadata::PostgresOfferMetadataStore,
        postgres_trade::PostgresTradeRepository,
    },
    auth::AuthService,
    domain::{EntitlementId, TradeId},
    guest::GuestSessionService,
    handlers::marketplace::{MarketplaceState, router},
    marketplace::MarketplaceService,
    ports::*,
    trade::TradeService,
};
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tower::ServiceExt;
use uuid::Uuid;

struct Database {
    pool: PgPool,
    admin: PgPool,
    schema: String,
}

#[derive(Default)]
struct TestRail {
    inner: MemoryPaymentRail,
    offline: AtomicBool,
}
#[async_trait]
impl PaymentRail for TestRail {
    async fn create_invoice(&self, r: InvoiceRequest) -> PortResult<Invoice> {
        self.inner.create_invoice(r).await
    }
    async fn invoice(&self, id: PaymentId) -> PortResult<Invoice> {
        if self.offline.load(Ordering::SeqCst) {
            Err(PortError::Unavailable)
        } else {
            self.inner.invoice(id).await
        }
    }
    async fn settle(&self, id: PaymentId) -> PortResult<Invoice> {
        self.inner.settle(id).await
    }
    async fn cancel(&self, id: PaymentId) -> PortResult<Invoice> {
        if self.offline.load(Ordering::SeqCst) {
            Err(PortError::Unavailable)
        } else {
            self.inner.cancel(id).await
        }
    }
}
struct Actor {
    id: Uuid,
    token: String,
}
struct Fixture {
    db: Database,
    app: Router,
    service: Arc<TradeService>,
    rail: Arc<TestRail>,
    seller: Actor,
    buyer: Actor,
    other: Actor,
}
struct Reply {
    status: StatusCode,
    body: Value,
    location: Option<String>,
}
impl Fixture {
    async fn new() -> Self {
        let db = Database::new().await;
        let auth = Arc::new(
            AuthService::new(
                Arc::new(PostgresAccountStore::new(db.pool.clone())),
                b"marketplace-test-key-with-32-bytes",
            )
            .unwrap(),
        );
        let mut actors = Vec::new();
        for name in ["seller", "buyer", "other"] {
            let session = auth
                .register(
                    format!("{name}@example.com"),
                    "a sufficiently long test password".into(),
                )
                .await
                .unwrap();
            actors.push(Actor {
                id: session.user.id,
                token: session.access_token,
            });
        }
        let rail = Arc::new(TestRail::default());
        let service = Arc::new(
            TradeService::new(
                Arc::new(PostgresTradeRepository::new(db.pool.clone())),
                rail.clone(),
                Duration::from_secs(300),
                Duration::ZERO,
                Duration::from_secs(30),
            )
            .unwrap(),
        );
        let credentials = Arc::new(PostgresStore::new(db.pool.clone()));
        let marketplace = Arc::new(
            MarketplaceService::with_credentials_and_metadata(
                Arc::new(PostgresMarketplaceRead::new(db.pool.clone())),
                service.clone(),
                credentials.clone(),
                Arc::new(PostgresOfferMetadataStore::new(db.pool.clone())),
            )
            .with_merchant_offer_store(credentials),
        );
        let app = router(MarketplaceState {
            auth,
            service: marketplace,
            guests: Arc::new(
                GuestSessionService::new(
                    Arc::new(PostgresGuestSessionStore::new(db.pool.clone())),
                    chrono::Duration::days(30),
                )
                .unwrap(),
            ),
        });
        let seller = actors.remove(0);
        let buyer = actors.remove(0);
        let other = actors.remove(0);
        Self {
            db,
            app,
            service,
            rail,
            seller,
            buyer,
            other,
        }
    }
    async fn send(
        &self,
        method: &str,
        path: &str,
        actor: Option<&Actor>,
        key: Option<Uuid>,
        body: Option<Value>,
    ) -> Reply {
        let mut request = Request::builder().method(method).uri(path);
        if let Some(actor) = actor {
            request = request.header("authorization", format!("Bearer {}", actor.token));
        }
        if let Some(key) = key {
            request = request.header("idempotency-key", key.to_string());
        }
        let body = if let Some(body) = body {
            request = request.header("content-type", "application/json");
            Body::from(body.to_string())
        } else {
            Body::empty()
        };
        let response = self
            .app
            .clone()
            .oneshot(request.body(body).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let location = response
            .headers()
            .get("location")
            .map(|v| v.to_str().unwrap().to_owned());
        assert_eq!(response.headers().get("cache-control").unwrap(), "no-store");
        let bytes = to_bytes(response.into_body(), 128 * 1024).await.unwrap();
        Reply {
            status,
            body: serde_json::from_slice(&bytes).unwrap(),
            location,
        }
    }
    async fn provision(&self, owner: Uuid) -> Credential {
        self.db
            .store()
            .create_available(EntitlementId(Uuid::new_v4()), owner)
            .await
            .unwrap()
    }
    fn listing_body(entitlement: EntitlementId) -> Value {
        json!({"entitlement_id":entitlement.0,"amount_shannons":"1000000","expires_at":(Utc::now()+chrono::Duration::hours(1)).to_rfc3339()})
    }
    async fn listed(&self) -> (Uuid, Credential, Value) {
        let credential = self.provision(self.seller.id).await;
        let id = Uuid::new_v4();
        let body = Self::listing_body(credential.entitlement_id);
        let response = self
            .send(
                "POST",
                "/v1/listings",
                Some(&self.seller),
                Some(id),
                Some(body.clone()),
            )
            .await;
        assert_eq!(response.status, StatusCode::CREATED, "{}", response.body);
        assert_eq!(response.location.unwrap(), format!("/v1/listings/{id}"));
        assert_eq!(response.body["share_url"], format!("/offers/{id}"));
        (id, credential, body)
    }
    fn purchase_body(id: Uuid) -> Value {
        json!({"listing_id":id,"expected_amount_shannons":"1000000"})
    }
    async fn checkout(&self, listing: Uuid, trade: Uuid, actor: &Actor) -> Reply {
        self.send(
            "POST",
            "/v1/trades",
            Some(actor),
            Some(trade),
            Some(Self::purchase_body(listing)),
        )
        .await
    }
    async fn received(&self, id: Uuid, buyer: Uuid) {
        let trade = self.service.get(TradeId(id), buyer).await.unwrap();
        self.rail
            .inner
            .simulate_receive(trade.payment.payment_id)
            .await
            .unwrap();
    }
    async fn finish(self) {
        self.db.finish().await;
    }
}

#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL; HTTP workflow with simulated payments"]
async fn http_checkout_transfers_ownership_and_replays_without_duplicate_charge() {
    let f = Fixture::new().await;
    let (listing, credential, listing_body) = f.listed().await;
    let trade = Uuid::new_v4();
    assert_eq!(
        f.send(
            "POST",
            "/v1/listings",
            Some(&f.seller),
            Some(listing),
            Some(listing_body.clone())
        )
        .await
        .status,
        StatusCode::CREATED
    );
    let first = f.checkout(listing, trade, &f.buyer).await;
    assert_eq!(first.status, StatusCode::ACCEPTED);
    assert_eq!(first.body["status"], "creating_invoice");
    assert_eq!(first.location.unwrap(), format!("/v1/trades/{trade}"));
    assert_eq!(f.checkout(listing, trade, &f.buyer).await.body, first.body);
    f.service.tick().await.unwrap();
    let buyer = f
        .send(
            "GET",
            &format!("/v1/trades/{trade}"),
            Some(&f.buyer),
            None,
            None,
        )
        .await;
    assert!(
        buyer.body["payment_request"]
            .as_str()
            .unwrap()
            .starts_with("memory-only:")
    );
    assert!(buyer.body.get("payment_preimage").is_none());
    assert!(buyer.body.get("payment_hash").is_none());
    let seller = f
        .send(
            "GET",
            &format!("/v1/trades/{trade}"),
            Some(&f.seller),
            None,
            None,
        )
        .await;
    assert!(seller.body["payment_request"].is_null());
    assert_eq!(
        f.send(
            "GET",
            &format!("/v1/trades/{trade}"),
            Some(&f.other),
            None,
            None
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );
    f.received(trade, f.buyer.id).await;
    for _ in 0..3 {
        f.service.tick().await.unwrap();
    }
    let done = f.checkout(listing, trade, &f.buyer).await;
    assert_eq!(done.status, StatusCode::OK);
    assert_eq!(done.body["status"], "completed");
    assert!(done.body["credential_id"].is_string());
    assert!(done.body["payment_request"].is_null());
    let path = format!("/v1/entitlements/{}", credential.entitlement_id.0);
    assert_eq!(
        f.send("GET", &path, Some(&f.seller), None, None)
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        f.send("GET", &path, Some(&f.buyer), None, None)
            .await
            .status,
        StatusCode::OK
    );
    assert_eq!(
        f.send("GET", &path, Some(&f.buyer), None, None).await.body["listing_id"],
        listing.to_string()
    );
    assert_eq!(
        f.send(
            "POST",
            "/v1/listings",
            Some(&f.seller),
            Some(listing),
            Some(listing_body)
        )
        .await
        .status,
        StatusCode::CREATED
    ); // original listing replay after transfer
    assert!(!f.db.store().credential(credential.id).await.unwrap().active);
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM trade_workflows")
        .fetch_one(&f.db.pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
    f.finish().await;
}

#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL; HTTP workflow with simulated payments"]
async fn browsing_paginates_and_filters_expired_reserved_and_redeemed_entitlements() {
    let f = Fixture::new().await;
    let mut credentials = Vec::new();
    for n in 1..=5 {
        let credential = f.provision(f.seller.id).await;
        assert_eq!(
            f.send(
                "POST",
                "/v1/listings",
                Some(&f.seller),
                Some(Uuid::from_u128(n)),
                Some(Fixture::listing_body(credential.entitlement_id))
            )
            .await
            .status,
            StatusCode::CREATED
        );
        credentials.push(credential);
    }
    sqlx::query("UPDATE listings SET expires_at=clock_timestamp()-interval '1 second' WHERE id=$1")
        .bind(Uuid::from_u128(2))
        .execute(&f.db.pool)
        .await
        .unwrap();
    assert_eq!(
        f.checkout(Uuid::from_u128(3), Uuid::new_v4(), &f.buyer)
            .await
            .status,
        StatusCode::ACCEPTED
    );
    f.db.store()
        .redeem(credentials[3].id, f.seller.id)
        .await
        .unwrap();
    let page = f
        .send("GET", "/v1/listings?limit=1", None, None, None)
        .await;
    assert_eq!(page.status, StatusCode::OK);
    assert_eq!(page.body["items"][0]["id"], Uuid::from_u128(1).to_string());
    let next = f
        .send(
            "GET",
            &format!(
                "/v1/listings?limit=1&after={}",
                page.body["next_cursor"].as_str().unwrap()
            ),
            None,
            None,
            None,
        )
        .await;
    assert_eq!(next.body["items"][0]["id"], Uuid::from_u128(5).to_string());
    assert!(next.body["next_cursor"].is_null());
    for id in [2, 3, 4] {
        assert_eq!(
            f.send(
                "GET",
                &format!("/v1/listings/{}", Uuid::from_u128(id)),
                None,
                None,
                None
            )
            .await
            .status,
            StatusCode::NOT_FOUND
        );
    }
    let expired = f
        .send(
            "GET",
            &format!("/v1/entitlements/{}", credentials[1].entitlement_id.0),
            Some(&f.seller),
            None,
            None,
        )
        .await;
    assert_eq!(expired.body["listing_id"], Uuid::from_u128(2).to_string());
    let own = f.provision(f.buyer.id).await;
    let page = f
        .send("GET", "/v1/me/entitlements", Some(&f.buyer), None, None)
        .await;
    assert_eq!(page.body["items"].as_array().unwrap().len(), 1);
    assert_eq!(
        page.body["items"][0]["id"],
        own.entitlement_id.0.to_string()
    );
    assert!(page.body["items"][0]["listing_id"].is_null());
    let first = f
        .send(
            "GET",
            "/v1/me/entitlements?limit=2",
            Some(&f.seller),
            None,
            None,
        )
        .await;
    let second = f
        .send(
            "GET",
            &format!(
                "/v1/me/entitlements?limit=2&after={}",
                first.body["next_cursor"].as_str().unwrap()
            ),
            Some(&f.seller),
            None,
            None,
        )
        .await;
    assert_ne!(first.body["items"][0]["id"], second.body["items"][0]["id"]);
    for query in ["limit=0", "limit=101", "after=invalid", "unexpected=true"] {
        assert_eq!(
            f.send("GET", &format!("/v1/listings?{query}"), None, None, None)
                .await
                .status,
            StatusCode::BAD_REQUEST
        );
    }
    f.finish().await;
}

#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL; HTTP workflow with simulated payments"]
async fn authentication_ownership_quote_and_input_boundaries_are_enforced() {
    let f = Fixture::new().await;
    let (listing, credential, body) = f.listed().await;
    for (method, path) in [
        ("GET", "/v1/me/entitlements"),
        ("POST", "/v1/listings"),
        ("POST", "/v1/trades"),
    ] {
        assert_eq!(
            f.send(method, path, None, None, None).await.status,
            StatusCode::UNAUTHORIZED
        );
    }
    assert_eq!(
        f.send(
            "GET",
            &format!("/v1/entitlements/{}", credential.entitlement_id.0),
            Some(&f.other),
            None,
            None
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        f.send(
            "POST",
            "/v1/listings",
            Some(&f.other),
            Some(Uuid::new_v4()),
            Some(body.clone())
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );
    let mut spoof = body.clone();
    spoof["seller_id"] = json!(f.seller.id);
    assert_eq!(
        f.send(
            "POST",
            "/v1/listings",
            Some(&f.other),
            Some(Uuid::new_v4()),
            Some(spoof)
        )
        .await
        .status,
        StatusCode::BAD_REQUEST
    );
    for price in ["0", "-1", "1.2", "18446744073709551616"] {
        let mut bad = body.clone();
        bad["amount_shannons"] = json!(price);
        assert_eq!(
            f.send(
                "POST",
                "/v1/listings",
                Some(&f.seller),
                Some(Uuid::new_v4()),
                Some(bad)
            )
            .await
            .status,
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
    let mut changed = body.clone();
    changed["amount_shannons"] = json!("2");
    assert_eq!(
        f.send(
            "POST",
            "/v1/listings",
            Some(&f.seller),
            Some(listing),
            Some(changed)
        )
        .await
        .status,
        StatusCode::CONFLICT
    );
    assert_eq!(
        f.send(
            "POST",
            "/v1/trades",
            Some(&f.buyer),
            None,
            Some(Fixture::purchase_body(listing))
        )
        .await
        .status,
        StatusCode::BAD_REQUEST
    );
    let mut spoof = Fixture::purchase_body(listing);
    spoof["buyer_id"] = json!(f.other.id);
    assert_eq!(
        f.send(
            "POST",
            "/v1/trades",
            Some(&f.buyer),
            Some(Uuid::new_v4()),
            Some(spoof)
        )
        .await
        .status,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        f.send(
            "POST",
            "/v1/trades",
            Some(&f.buyer),
            Some(Uuid::new_v4()),
            Some(json!({"listing_id":listing,"expected_amount_shannons":"1"}))
        )
        .await
        .status,
        StatusCode::CONFLICT
    );
    assert_eq!(
        f.checkout(listing, Uuid::new_v4(), &f.seller).await.status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        f.send("GET", "/v1/listings/not-a-uuid", None, None, None)
            .await
            .status,
        StatusCode::BAD_REQUEST
    );
    f.finish().await;
}

#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL; HTTP workflow with simulated payments"]
async fn competing_http_checkouts_and_conflicting_retries_are_safe() {
    let f = Fixture::new().await;
    let (listing, _, _) = f.listed().await;
    let a = Uuid::new_v4();
    let b = Uuid::new_v4();
    let (first, second) = tokio::join!(
        f.checkout(listing, a, &f.buyer),
        f.checkout(listing, b, &f.other)
    );
    let (winner, id) = match (first.status, second.status) {
        (StatusCode::ACCEPTED, StatusCode::CONFLICT) => (&f.buyer, a),
        (StatusCode::CONFLICT, StatusCode::ACCEPTED) => (&f.other, b),
        other => panic!("unexpected {other:?}"),
    };
    assert_eq!(
        f.checkout(listing, id, winner).await.status,
        StatusCode::ACCEPTED
    );
    let loser = if winner.id == f.buyer.id {
        &f.other
    } else {
        &f.buyer
    };
    assert_eq!(
        f.checkout(listing, id, loser).await.status,
        StatusCode::CONFLICT
    );
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM trade_workflows")
        .fetch_one(&f.db.pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
    f.finish().await;
}

#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL; HTTP workflow with simulated payments"]
async fn cancellation_is_asynchronous_buyer_only_and_retryable() {
    let f = Fixture::new().await;
    let (listing, credential, _) = f.listed().await;
    let id = Uuid::new_v4();
    f.checkout(listing, id, &f.buyer).await;
    let path = format!("/v1/trades/{id}/cancel");
    assert_eq!(
        f.send("POST", &path, Some(&f.seller), None, None)
            .await
            .status,
        StatusCode::FORBIDDEN
    );
    let request = f.send("POST", &path, Some(&f.buyer), None, None).await;
    assert_eq!(request.status, StatusCode::ACCEPTED);
    assert_eq!(request.body["cancellation_requested"], true);
    assert_ne!(request.body["status"], "cancelled");
    assert!(request.body["payment_request"].is_null());
    f.service.tick().await.unwrap();
    f.service.tick().await.unwrap();
    let confirmed = f.send("POST", &path, Some(&f.buyer), None, None).await;
    assert_eq!(confirmed.status, StatusCode::OK);
    assert_eq!(confirmed.body["status"], "cancelled");
    let next = Uuid::new_v4();
    assert_eq!(
        f.checkout(listing, next, &f.other).await.status,
        StatusCode::ACCEPTED
    );
    f.send("POST", &path, Some(&f.buyer), None, None).await;
    assert_eq!(
        f.db.store()
            .get(credential.entitlement_id)
            .await
            .unwrap()
            .reservation
            .unwrap()
            .trade_id,
        TradeId(next)
    );
    f.finish().await;
}

#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL; HTTP workflow with simulated payments"]
async fn cancellation_cannot_reverse_a_settlement_decision() {
    let f = Fixture::new().await;
    let (listing, _, _) = f.listed().await;
    let id = Uuid::new_v4();
    f.checkout(listing, id, &f.buyer).await;
    f.service.tick().await.unwrap();
    f.received(id, f.buyer.id).await;
    f.service.tick().await.unwrap();
    assert_eq!(
        f.send(
            "POST",
            &format!("/v1/trades/{id}/cancel"),
            Some(&f.buyer),
            None,
            None
        )
        .await
        .status,
        StatusCode::CONFLICT
    );
    f.service.tick().await.unwrap();
    f.service.tick().await.unwrap();
    assert_eq!(
        f.send(
            "GET",
            &format!("/v1/trades/{id}"),
            Some(&f.buyer),
            None,
            None
        )
        .await
        .body["status"],
        "completed"
    );
    f.finish().await;
}

#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL; HTTP workflow with simulated payments"]
async fn unknown_payment_outcomes_are_visible_without_releasing_or_inviting_payment() {
    let f = Fixture::new().await;
    let (listing, _, _) = f.listed().await;
    let id = Uuid::new_v4();
    f.checkout(listing, id, &f.buyer).await;
    f.service.tick().await.unwrap();
    f.rail.offline.store(true, Ordering::SeqCst);
    assert_eq!(f.service.tick().await, Err(PortError::Unavailable));
    let status = f
        .send(
            "GET",
            &format!("/v1/trades/{id}"),
            Some(&f.buyer),
            None,
            None,
        )
        .await;
    assert_eq!(status.status, StatusCode::OK);
    assert_eq!(status.body["unresolved"], true);
    assert!(status.body["payment_request"].is_null());
    assert_eq!(
        f.checkout(listing, Uuid::new_v4(), &f.other).await.status,
        StatusCode::CONFLICT
    );
    f.finish().await;
}

#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL; HTTP workflow with simulated payments"]
async fn redemption_is_owner_only_atomic_and_single_use() {
    let f = Fixture::new().await;
    let (listing, credential, _) = f.listed().await;
    let path = format!("/v1/entitlements/{}/redeem", credential.entitlement_id.0);
    assert_eq!(
        f.send("POST", &path, Some(&f.other), None, None)
            .await
            .status,
        StatusCode::FORBIDDEN
    );
    let redeemed = f.send("POST", &path, Some(&f.seller), None, None).await;
    assert_eq!(redeemed.status, StatusCode::OK);
    assert_eq!(redeemed.body["status"], "redeemed");
    assert_eq!(redeemed.body["listing_id"], listing.to_string());
    assert_eq!(
        f.send("POST", &path, Some(&f.seller), None, None)
            .await
            .status,
        StatusCode::CONFLICT
    );
    assert!(!f.db.store().credential(credential.id).await.unwrap().active);
    let count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM redemptions WHERE entitlement_id = $1")
            .bind(credential.entitlement_id.0)
            .fetch_one(&f.db.pool)
            .await
            .unwrap();
    assert_eq!(count, 1);
    f.finish().await;
}

#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL; HTTP workflow with simulated payments"]
async fn merchant_offer_creation_persists_complete_metadata_and_retries_exactly() {
    let f = Fixture::new().await;
    let key = Uuid::new_v4();
    let start = Utc::now() + chrono::Duration::hours(1);
    let end = start + chrono::Duration::hours(8);
    let body = json!({
        "title":"Seven gym sessions",
        "description":"Seven sessions at Form Studio.",
        "categories":["fitness","wellness"],
        "merchant":{"name":"Form Studio","location":"Lekki Phase 1, Lagos"},
        "city":"Lagos",
        "currency":"NGN",
        "unit":"sessions",
        "remaining":7,
        "amount_shannons":"1000000",
        "expires_at":(Utc::now()+chrono::Duration::days(7)).to_rfc3339(),
        "redemption":"Present your Pass at reception.",
        "restrictions":"Valid at the Lekki studio only.",
        "redemption_start_at":start.to_rfc3339(),
        "redemption_end_at":end.to_rfc3339()
    });
    assert_eq!(
        f.send(
            "POST",
            "/v1/merchant/offers",
            None,
            Some(key),
            Some(body.clone())
        )
        .await
        .status,
        StatusCode::UNAUTHORIZED
    );
    let created = f
        .send(
            "POST",
            "/v1/merchant/offers",
            Some(&f.seller),
            Some(key),
            Some(body.clone()),
        )
        .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    assert_eq!(created.body["id"], key.to_string());
    assert_eq!(created.body["metadata"]["title"], "Seven gym sessions");
    assert_eq!(created.body["metadata"]["merchant"]["verified"], false);
    assert_eq!(
        created.body["metadata"]["redemption"],
        "Present your Pass at reception."
    );
    assert_eq!(
        created.body["metadata"]["restrictions"],
        "Valid at the Lekki studio only."
    );
    assert_eq!(created.body["pass"]["remaining"], 7);

    let replay = f
        .send(
            "POST",
            "/v1/merchant/offers",
            Some(&f.seller),
            Some(key),
            Some(body.clone()),
        )
        .await;
    assert_eq!(replay.status, StatusCode::OK);
    assert_eq!(replay.body["id"], key.to_string());

    let public = f
        .send("GET", &format!("/v1/listings/{key}"), None, None, None)
        .await;
    assert_eq!(public.status, StatusCode::OK);
    assert_eq!(
        public.body["metadata"]["categories"],
        json!(["fitness", "wellness"])
    );
    assert_eq!(
        chrono::DateTime::parse_from_rfc3339(
            public.body["metadata"]["redemption_start_at"]
                .as_str()
                .unwrap()
        )
        .unwrap()
        .timestamp_micros(),
        start.timestamp_micros()
    );

    let owned = f
        .send("GET", "/v1/me/entitlements", Some(&f.seller), None, None)
        .await;
    assert_eq!(owned.body["items"].as_array().unwrap().len(), 1);
    assert_eq!(owned.body["items"][0]["listing_id"], key.to_string());
    assert_eq!(owned.body["items"][0]["pass"]["unit"], "sessions");

    let mut changed = body.clone();
    changed["title"] = json!("A different title");
    assert_eq!(
        f.send(
            "POST",
            "/v1/merchant/offers",
            Some(&f.seller),
            Some(key),
            Some(changed)
        )
        .await
        .status,
        StatusCode::CONFLICT
    );
    assert_eq!(
        f.send(
            "POST",
            "/v1/merchant/offers",
            Some(&f.other),
            Some(key),
            Some(body)
        )
        .await
        .status,
        StatusCode::CONFLICT
    );
    f.finish().await;
}

#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL"]
async fn unavailable_database_returns_json_503_without_internal_details() {
    let f = Fixture::new().await;
    f.db.pool.close().await;
    let result = f.send("GET", "/v1/listings", None, None, None).await;
    assert_eq!(result.status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(result.body["status"], "503");
    assert!(!result.body.to_string().contains("SELECT"));
    f.finish().await;
}

#[test]
fn openapi_documents_public_browse_and_protected_commands() {
    use utoipa::OpenApi;
    let api = serde_json::to_value(server::openapi::ApiDoc::openapi()).unwrap();
    for path in [
        "/v1/me/entitlements",
        "/v1/entitlements/{id}",
        "/v1/entitlements/{id}/redeem",
        "/v1/listings",
        "/v1/listings/{id}",
        "/v1/merchant/offers",
        "/v1/trades",
        "/v1/trades/{id}",
        "/v1/trades/{id}/cancel",
    ] {
        assert!(api["paths"].get(path).is_some());
    }
    assert!(
        api["paths"]["/v1/listings"]["get"]
            .get("security")
            .is_none()
    );
    assert!(api["paths"]["/v1/trades"]["post"]["security"].is_array());
    assert!(api["paths"]["/v1/merchant/offers"]["post"]["security"].is_array());
    assert!(api["components"]["schemas"]["CreateMerchantOffer"].is_object());
    assert!(
        api["components"]["schemas"]["EntitlementResponse"]["properties"]["listing_id"].is_object()
    );
    assert_eq!(
        api["components"]["schemas"]["ListingResponse"]["properties"]["amount_shannons"]["type"],
        "string"
    );
    assert_eq!(
        api["components"]["schemas"]["ListingResponse"]["properties"]["share_url"]["type"],
        "string"
    );
    for property in ["status", "listed_at", "pass", "metadata"] {
        assert!(
            api["components"]["schemas"]["ListingResponse"]["properties"]
                .get(property)
                .is_some(),
            "missing ListingResponse.{property}"
        );
    }
    assert_eq!(
        api["components"]["schemas"]["UnitPass"]["properties"]["type"]["type"],
        "string"
    );
    assert!(api["components"]["schemas"]["OfferMedia"].is_object());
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
