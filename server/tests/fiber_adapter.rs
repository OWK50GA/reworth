//! HTTP contract tests with a fake Fiber RPC and REAL PostgreSQL intent storage.
//! These do not move funds or establish live Fiber compatibility.
use axum::{Json, Router, extract::State, routing::post};
use serde_json::{Value, json};
use server::{
    adapters::fiber::{FiberOptions, FiberPaymentRail},
    domain::TradeId,
    ports::*,
};
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::{collections::HashMap, sync::Arc, time::Duration};
use tokio::sync::Mutex;
use uuid::Uuid;

#[derive(Default)]
struct Fake {
    invoices: HashMap<String, Value>,
    calls: Vec<Value>,
    lose_create_response: bool,
    lose_settle_response: bool,
    settle_pending: bool,
    malformed: bool,
    delay_mutation_response: bool,
}
type Shared = Arc<Mutex<Fake>>;

async fn rpc(State(shared): State<Shared>, Json(call): Json<Value>) -> Json<Value> {
    let mut state = shared.lock().await;
    state.calls.push(call.clone());
    if state.malformed {
        return Json(json!({"jsonrpc":"2.0", "id":"wrong", "result":{}}));
    }
    let params = &call["params"][0];
    let hash = params["payment_hash"].as_str().unwrap().to_owned();
    let error = |message: &str| {
        Json(json!({"jsonrpc":"2.0", "id":call["id"], "error":{"code":-32000,"message":message}}))
    };
    let result = match call["method"].as_str().unwrap() {
        "new_invoice" => {
            assert!(params.get("payment_preimage").is_none());
            assert_eq!(params["hash_algorithm"], "sha256");
            assert_eq!(params["amount"], "0xf4240");
            assert_eq!(params["expiry"], "0x258");
            assert_eq!(params["final_expiry_delta"], "0x36ee800");
            if state.invoices.contains_key(&hash) {
                return error("invoice already exists");
            }
            let value = json!({"invoice_address":format!("fake-invoice-{hash}"), "status":"Open", "invoice":{
                "amount":params["amount"], "currency":params["currency"],
                "data":{"payment_hash":hash,"attrs":[{"hash_algorithm":"sha256"}]}
            }});
            state.invoices.insert(hash.clone(), value.clone());
            if state.lose_create_response {
                return error("injected lost create response");
            }
            value
        }
        "get_invoice" => match state.invoices.get(&hash) {
            Some(value) => value.clone(),
            None => return error("invoice not found"),
        },
        "settle_invoice" => {
            let preimage = hex::decode(
                params["payment_preimage"]
                    .as_str()
                    .unwrap()
                    .trim_start_matches("0x"),
            )
            .unwrap();
            let computed = format!(
                "0x{}",
                hex::encode(ring::digest::digest(&ring::digest::SHA256, &preimage))
            );
            assert_eq!(computed, hash);
            if !state.settle_pending {
                state.invoices.get_mut(&hash).unwrap()["status"] = json!("Paid");
            }
            if state.lose_settle_response {
                return error("injected lost settle response");
            }
            json!({})
        }
        "cancel_invoice" => {
            state.invoices.get_mut(&hash).unwrap()["status"] = json!("Cancelled");
            state.invoices[&hash].clone()
        }
        method => panic!("unexpected method {method}"),
    };
    let delay = state.delay_mutation_response && call["method"] != "get_invoice";
    drop(state);
    if delay {
        tokio::time::sleep(Duration::from_millis(2100)).await;
    }
    Json(json!({"jsonrpc":"2.0", "id":call["id"], "result":result}))
}

struct Harness {
    pool: PgPool,
    admin: PgPool,
    schema: String,
    url: String,
    fake: Shared,
    task: tokio::task::JoinHandle<()>,
}
impl Harness {
    async fn new() -> Self {
        let url = std::env::var("TEST_DATABASE_URL")
            .expect("TEST_DATABASE_URL must name a disposable PostgreSQL database");
        let admin = PgPoolOptions::new()
            .max_connections(1)
            .connect(&url)
            .await
            .unwrap();
        let schema = format!("fiber_test_{}", Uuid::new_v4().simple());
        sqlx::query(&format!("CREATE SCHEMA {schema}"))
            .execute(&admin)
            .await
            .unwrap();
        let search = format!("SET search_path TO {schema}");
        let pool = PgPoolOptions::new()
            .max_connections(5)
            .after_connect(move |c, _| {
                let search = search.clone();
                Box::pin(async move {
                    sqlx::query(&search).execute(c).await?;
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
        let fake = Shared::default();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let app = Router::new().route("/", post(rpc)).with_state(fake.clone());
        let task = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        Self {
            pool,
            admin,
            schema,
            url,
            fake,
            task,
        }
    }
    fn rail(&self, key: [u8; 32]) -> FiberPaymentRail {
        FiberPaymentRail::new(
            self.pool.clone(),
            FiberOptions {
                rpc_url: self.url.clone(),
                currency: "Fibt".into(),
                invoice_expiry_seconds: 600,
                final_expiry_delta_ms: 57_600_000,
                rpc_timeout: Duration::from_secs(2),
            },
            key,
            None,
        )
        .unwrap()
    }
    async fn status(&self, status: &str) {
        for invoice in self.fake.lock().await.invoices.values_mut() {
            if !matches!(
                invoice["status"].as_str(),
                Some("Cancelled" | "Paid" | "Expired")
            ) {
                invoice["status"] = json!(status);
            }
        }
    }
    async fn finish(self) {
        self.task.abort();
        self.pool.close().await;
        sqlx::query(&format!("DROP SCHEMA {} CASCADE", self.schema))
            .execute(&self.admin)
            .await
            .unwrap();
        self.admin.close().await;
    }
}
fn request() -> InvoiceRequest {
    InvoiceRequest {
        payment_id: PaymentId(Uuid::new_v4()),
        trade_id: TradeId(Uuid::new_v4()),
        amount_shannons: 1_000_000.try_into().unwrap(),
    }
}

#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL; fake Fiber HTTP server, no real payments"]
async fn hold_flow_and_restart_reuse_durable_intent() {
    let h = Harness::new().await;
    let rail = h.rail([7; 32]);
    let r = request();
    let created = rail.create_invoice(r.clone()).await.unwrap();
    assert_eq!(created.status, InvoiceStatus::Open);
    assert_eq!(rail.settle(r.payment_id).await, Err(PortError::Conflict));
    drop(rail);
    let rail = h.rail([7; 32]);
    assert_eq!(rail.create_invoice(r.clone()).await.unwrap(), created);
    h.status("Received").await;
    assert_eq!(
        rail.settle(r.payment_id).await.unwrap().status,
        InvoiceStatus::Settled
    );
    assert_eq!(
        rail.settle(r.payment_id).await.unwrap().status,
        InvoiceStatus::Settled
    );
    assert_eq!(rail.cancel(r.payment_id).await, Err(PortError::Conflict));
    assert_eq!(
        h.fake
            .lock()
            .await
            .calls
            .iter()
            .filter(|c| c["method"] == "new_invoice")
            .count(),
        1
    );
    h.finish().await;
}

#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL; fake Fiber HTTP server, no real payments"]
async fn conflicting_retries_and_changed_keys_do_not_make_rpc_calls() {
    let h = Harness::new().await;
    let rail = h.rail([7; 32]);
    let r = request();
    rail.create_invoice(r.clone()).await.unwrap();
    let count = h.fake.lock().await.calls.len();
    assert_eq!(
        rail.create_invoice(InvoiceRequest {
            amount_shannons: 2.try_into().unwrap(),
            ..r.clone()
        })
        .await,
        Err(PortError::Conflict)
    );
    assert_eq!(
        rail.create_invoice(InvoiceRequest {
            payment_id: PaymentId(Uuid::new_v4()),
            ..r.clone()
        })
        .await,
        Err(PortError::Conflict)
    );
    assert_eq!(
        h.rail([8; 32]).settle(r.payment_id).await,
        Err(PortError::Conflict)
    );
    assert_eq!(h.fake.lock().await.calls.len(), count);
    h.finish().await;
}

#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL; fake Fiber HTTP server, no real payments"]
async fn readback_resolves_ambiguous_mutation_responses() {
    let h = Harness::new().await;
    let rail = h.rail([7; 32]);
    let r = request();
    h.fake.lock().await.lose_create_response = true;
    rail.create_invoice(r.clone()).await.unwrap();
    h.status("Received").await;
    h.fake.lock().await.settle_pending = true;
    assert_eq!(
        rail.settle(r.payment_id).await.unwrap().status,
        InvoiceStatus::Received
    );
    h.fake.lock().await.settle_pending = false;
    h.fake.lock().await.lose_settle_response = true;
    assert_eq!(
        rail.settle(r.payment_id).await.unwrap().status,
        InvoiceStatus::Settled
    );
    h.fake.lock().await.malformed = true;
    assert_eq!(
        rail.invoice(r.payment_id).await,
        Err(PortError::Unavailable)
    );
    h.finish().await;
}

#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL; fake Fiber HTTP server, no real payments"]
async fn cancellation_expiry_and_missing_node_state_are_distinct() {
    let h = Harness::new().await;
    let rail = h.rail([7; 32]);
    for received in [false, true] {
        let r = request();
        rail.create_invoice(r.clone()).await.unwrap();
        if received {
            h.status("Received").await;
        }
        assert_eq!(
            rail.cancel(r.payment_id).await.unwrap().status,
            InvoiceStatus::Cancelled
        );
        assert_eq!(
            rail.cancel(r.payment_id).await.unwrap().status,
            InvoiceStatus::Cancelled
        );
        assert_eq!(rail.settle(r.payment_id).await, Err(PortError::Conflict));
    }
    let r = request();
    rail.create_invoice(r.clone()).await.unwrap();
    h.status("Expired").await;
    assert_eq!(
        rail.invoice(r.payment_id).await.unwrap().status,
        InvoiceStatus::Expired
    );
    assert_eq!(rail.settle(r.payment_id).await, Err(PortError::Conflict));
    h.fake.lock().await.invoices.clear();
    assert_eq!(
        rail.invoice(r.payment_id).await,
        Err(PortError::Unavailable)
    );
    assert_eq!(
        rail.create_invoice(r.clone()).await,
        Err(PortError::Unavailable)
    );
    assert_eq!(
        rail.invoice(PaymentId(Uuid::new_v4())).await,
        Err(PortError::NotFound)
    );
    h.finish().await;
}

#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL; fake Fiber HTTP server, no real payments"]
async fn transport_timeouts_reconcile_without_duplicate_creation() {
    let h = Harness::new().await;
    let rail = h.rail([7; 32]);
    h.fake.lock().await.delay_mutation_response = true;
    let r = request();
    rail.create_invoice(r.clone()).await.unwrap();
    h.status("Received").await;
    assert_eq!(
        rail.settle(r.payment_id).await.unwrap().status,
        InvoiceStatus::Settled
    );
    assert_eq!(
        h.fake
            .lock()
            .await
            .calls
            .iter()
            .filter(|c| c["method"] == "new_invoice")
            .count(),
        1
    );
    // A stale node observation must not regress durable Paid to Open.
    for value in h.fake.lock().await.invoices.values_mut() {
        value["status"] = json!("Open");
    }
    assert_eq!(
        rail.invoice(r.payment_id).await,
        Err(PortError::Unavailable)
    );
    h.finish().await;
}
