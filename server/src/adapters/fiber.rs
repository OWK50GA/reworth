//! Recipient-side Fiber hold invoices, pinned to source revision documented in
//! fiber-adapter.md. Does not send buyer payments or perform seller payouts.
use crate::{domain::TradeId, ports::*};
use async_trait::async_trait;
use ring::{digest, hmac};
use serde_json::{Value, json};
use sqlx::{FromRow, PgConnection, PgPool};
use std::time::Duration;
use uuid::Uuid;

/// Not Debug: the adapter holds a settlement derivation key and optional auth.
pub struct FiberPaymentRail {
    pool: PgPool,
    client: reqwest::Client,
    options: FiberOptions,
    key: hmac::Key,
    bearer_token: Option<String>,
}

pub struct FiberOptions {
    pub rpc_url: String,
    pub currency: String,
    pub invoice_expiry_seconds: u64,
    pub final_expiry_delta_ms: u64,
    pub rpc_timeout: Duration,
}

#[derive(FromRow)]
struct Intent {
    id: Uuid,
    trade_id: Uuid,
    amount_shannons: String,
    payment_hash: String,
    rpc_url: String,
    currency: String,
    invoice_address: Option<String>,
    expiry_seconds: i64,
    final_expiry_delta_ms: i64,
}

enum RpcError {
    Missing,
    Rejected,
    Unavailable,
}

impl FiberPaymentRail {
    /// key must be 32 random bytes, kept stable across restarts and backed up.
    /// Load from a dedicated secret file/manager, not a JWT secret or public ID.
    /// bearer_token supports an authenticated RPC proxy; it does not enable auth
    /// on a Fiber node that has no authentication configured.
    pub fn new(
        pool: PgPool,
        options: FiberOptions,
        key: [u8; 32],
        bearer_token: Option<String>,
    ) -> PortResult<Self> {
        let url = reqwest::Url::parse(&options.rpc_url).map_err(|_| PortError::Conflict)?;
        if !matches!(url.scheme(), "http" | "https")
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || !matches!(options.currency.as_str(), "Fibb" | "Fibt" | "Fibd")
            || options.invoice_expiry_seconds == 0
            || options.invoice_expiry_seconds > i64::MAX as u64
            || !(57_600_000..=1_209_600_000).contains(&options.final_expiry_delta_ms)
            || options.rpc_timeout.is_zero()
            || key == [0; 32]
        {
            return Err(PortError::Conflict);
        }
        let client = reqwest::Client::builder()
            .timeout(options.rpc_timeout)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| PortError::Unavailable)?;
        Ok(Self {
            pool,
            client,
            options,
            key: hmac::Key::new(hmac::HMAC_SHA256, &key),
            bearer_token,
        })
    }

    /// Startup read-only check: fail before workers run with a different key or
    /// node endpoint. No secrets or payment identifiers are logged.
    pub async fn verify_persisted_bindings(&self) -> PortResult<()> {
        use futures_util::TryStreamExt;
        let mut rows = sqlx::query_as::<_, (Uuid, String, String)>(
            "SELECT id, payment_hash, rpc_url FROM fiber_payments",
        )
        .fetch(&self.pool);
        while let Some((id, hash, endpoint)) =
            rows.try_next().await.map_err(|_| PortError::Unavailable)?
        {
            if hash != self.payment_hash(id) || endpoint != self.options.rpc_url {
                return Err(PortError::Conflict);
            }
        }
        Ok(())
    }

    fn preimage(&self, id: Uuid) -> hmac::Tag {
        let mut input = b"reworth/fiber/hold-preimage/v1\0".to_vec();
        input.extend_from_slice(id.as_bytes());
        hmac::sign(&self.key, &input)
    }

    fn payment_hash(&self, id: Uuid) -> String {
        format!(
            "0x{}",
            hex::encode(digest::digest(&digest::SHA256, self.preimage(id).as_ref()))
        )
    }

    async fn intent(&self, id: PaymentId) -> PortResult<Intent> {
        sqlx::query_as::<_, Intent>("SELECT * FROM fiber_payments WHERE id = $1")
            .bind(id.0)
            .fetch_optional(&self.pool)
            .await
            .map_err(|_| PortError::Unavailable)?
            .ok_or(PortError::NotFound)
    }

    async fn intent_on_connection(
        &self,
        connection: &mut PgConnection,
        id: PaymentId,
    ) -> PortResult<Intent> {
        sqlx::query_as::<_, Intent>("SELECT * FROM fiber_payments WHERE id = $1")
            .bind(id.0)
            .fetch_optional(&mut *connection)
            .await
            .map_err(|_| PortError::Unavailable)?
            .ok_or(PortError::NotFound)
    }

    fn check_binding(&self, intent: &Intent) -> PortResult<()> {
        // Never create/settle with a different key or silently switch nodes.
        if intent.rpc_url != self.options.rpc_url
            || intent.payment_hash != self.payment_hash(intent.id)
        {
            return Err(PortError::Conflict);
        }
        Ok(())
    }

    async fn rpc(&self, method: &str, params: Value) -> Result<Value, RpcError> {
        let id = Uuid::new_v4().to_string();
        let mut request = self
            .client
            .post(&self.options.rpc_url)
            .json(&json!({"jsonrpc":"2.0", "id":id, "method":method, "params":[params]}));
        if let Some(token) = &self.bearer_token {
            request = request.bearer_auth(token);
        }
        let response = request.send().await.map_err(|_| RpcError::Unavailable)?;
        if !response.status().is_success() {
            return Err(RpcError::Rejected);
        }
        let response: Value = response.json().await.map_err(|_| RpcError::Unavailable)?;
        if response["id"] != id || response["jsonrpc"] != "2.0" {
            return Err(RpcError::Unavailable);
        }
        if let Some(error) = response.get("error") {
            // Fiber uses -32000 with this exact message at the pinned revision.
            // Other node errors must never be interpreted as an absent invoice.
            if method == "get_invoice"
                && error["code"] == -32000
                && error["message"] == "invoice not found"
            {
                return Err(RpcError::Missing);
            }
            return Err(RpcError::Rejected);
        }
        response.get("result").cloned().ok_or(RpcError::Unavailable)
    }

    fn decode(&self, intent: &Intent, value: Value) -> PortResult<Invoice> {
        let status = match value["status"].as_str() {
            Some("Open") => InvoiceStatus::Open,
            Some("Received") => InvoiceStatus::Received,
            Some("Paid") => InvoiceStatus::Settled,
            Some("Cancelled") => InvoiceStatus::Cancelled,
            Some("Expired") => InvoiceStatus::Expired,
            _ => return Err(PortError::Unavailable),
        };
        let amount = intent
            .amount_shannons
            .parse::<u64>()
            .ok()
            .and_then(|a| a.try_into().ok())
            .ok_or(PortError::Unavailable)?;
        let invoice = &value["invoice"];
        let expected_amount = format!("0x{:x}", u64::from(amount));
        let attrs = invoice["data"]["attrs"]
            .as_array()
            .ok_or(PortError::Unavailable)?;
        if invoice["data"]["payment_hash"] != intent.payment_hash
            || invoice["currency"] != intent.currency
            || invoice["amount"] != expected_amount
            || !attrs.iter().any(|a| a["hash_algorithm"] == "sha256")
            || attrs.iter().any(|a| a.get("udt_script").is_some())
        {
            return Err(PortError::Unavailable);
        }
        let address = value["invoice_address"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or(PortError::Unavailable)?;
        Ok(Invoice {
            request: InvoiceRequest {
                payment_id: PaymentId(intent.id),
                trade_id: TradeId(intent.trade_id),
                amount_shannons: amount,
            },
            payment_request: address.to_owned(),
            status,
        })
    }

    async fn lookup(&self, intent: &Intent) -> Result<Option<Invoice>, PortError> {
        self.check_binding(intent)?;
        match self
            .rpc("get_invoice", json!({"payment_hash":intent.payment_hash}))
            .await
        {
            Ok(value) => {
                let invoice = self.decode(intent, value.clone())?;
                // Persist observations without allowing stale responses to
                // regress a terminal state or Received back to Open.
                let status = value["status"].as_str().ok_or(PortError::Unavailable)?;
                let updated = sqlx::query("UPDATE fiber_payments SET invoice_address = $2, last_status = $3 WHERE id = $1 AND (invoice_address IS NULL OR invoice_address = $2) AND (last_status IS NULL OR last_status = $3 OR last_status = 'Open' OR (last_status = 'Received' AND $3 IN ('Paid','Cancelled','Expired')))")
                    .bind(intent.id).bind(&invoice.payment_request).bind(status)
                    .execute(&self.pool).await.map_err(|_| PortError::Unavailable)?;
                if updated.rows_affected() != 1 {
                    return Err(PortError::Unavailable);
                }
                Ok(Some(invoice))
            }
            Err(RpcError::Missing) => Ok(None),
            Err(RpcError::Rejected) => Err(PortError::Unavailable),
            Err(RpcError::Unavailable) => Err(PortError::Unavailable),
        }
    }

    async fn lookup_on_connection(
        &self,
        connection: &mut PgConnection,
        intent: &Intent,
    ) -> Result<Option<Invoice>, PortError> {
        self.check_binding(intent)?;
        match self
            .rpc("get_invoice", json!({"payment_hash":intent.payment_hash}))
            .await
        {
            Ok(value) => {
                let invoice = self.decode(intent, value.clone())?;
                let status = value["status"].as_str().ok_or(PortError::Unavailable)?;
                let updated = sqlx::query("UPDATE fiber_payments SET invoice_address = $2, last_status = $3 WHERE id = $1 AND (invoice_address IS NULL OR invoice_address = $2) AND (last_status IS NULL OR last_status = $3 OR last_status = 'Open' OR (last_status = 'Received' AND $3 IN ('Paid','Cancelled','Expired')))")
                    .bind(intent.id).bind(&invoice.payment_request).bind(status)
                    .execute(&mut *connection)
                    .await
                    .map_err(|_| PortError::Unavailable)?;
                if updated.rows_affected() != 1 {
                    return Err(PortError::Unavailable);
                }
                Ok(Some(invoice))
            }
            Err(RpcError::Missing) => Ok(None),
            Err(RpcError::Rejected | RpcError::Unavailable) => Err(PortError::Unavailable),
        }
    }

    async fn create_invoice_locked(
        &self,
        connection: &mut PgConnection,
        request: InvoiceRequest,
    ) -> PortResult<Invoice> {
        let intent = self
            .intent_on_connection(connection, request.payment_id)
            .await
            .map_err(|error| {
                if error == PortError::NotFound {
                    PortError::Conflict
                } else {
                    error
                }
            })?;
        if intent.trade_id != request.trade_id.0
            || intent.amount_shannons != request.amount_shannons.to_string()
        {
            return Err(PortError::Conflict);
        }
        // Re-read after the advisory lock: another worker may have recorded the
        // invoice while this worker was waiting.
        if let Some(invoice) = self.lookup_on_connection(connection, &intent).await? {
            return Ok(invoice);
        }
        if intent.invoice_address.is_some() {
            return Err(PortError::Unavailable);
        }
        let result = self
            .rpc("new_invoice", json!({
                "amount":format!("0x{:x}", request.amount_shannons.get()),
                "currency":intent.currency, "payment_hash":intent.payment_hash,
                "hash_algorithm":"sha256", "expiry":format!("0x{:x}", intent.expiry_seconds),
                "final_expiry_delta":format!("0x{:x}", intent.final_expiry_delta_ms), "allow_mpp":false
            }))
            .await;
        // Readback wins over the RPC error because the node may have created the
        // invoice before the response was lost.
        match self.lookup_on_connection(connection, &intent).await? {
            Some(invoice) => Ok(invoice),
            None => match result {
                Ok(_) => Err(PortError::Unavailable),
                Err(RpcError::Rejected) => Err(PortError::Conflict),
                Err(RpcError::Missing | RpcError::Unavailable) => Err(PortError::Unavailable),
            },
        }
    }

    async fn change(&self, id: PaymentId, settle: bool) -> PortResult<Invoice> {
        let intent = self.intent(id).await?;
        let before = self.lookup(&intent).await?.ok_or(PortError::Unavailable)?;
        let target = if settle {
            InvoiceStatus::Settled
        } else {
            InvoiceStatus::Cancelled
        };
        if before.status == target {
            return Ok(before);
        }
        if (settle && before.status != InvoiceStatus::Received)
            || (!settle && !matches!(before.status, InvoiceStatus::Open | InvoiceStatus::Received))
        {
            return Err(PortError::Conflict);
        }
        let result = if settle {
            self.rpc("settle_invoice", json!({"payment_hash":intent.payment_hash, "payment_preimage":format!("0x{}", hex::encode(self.preimage(intent.id)))})).await
        } else {
            self.rpc(
                "cancel_invoice",
                json!({"payment_hash":intent.payment_hash}),
            )
            .await
        };
        // Always read back, including a timeout: the mutation may have succeeded.
        let after = self.lookup(&intent).await?.ok_or(PortError::Unavailable)?;
        if after.status == target {
            return Ok(after);
        }
        if matches!(
            after.status,
            InvoiceStatus::Settled | InvoiceStatus::Cancelled | InvoiceStatus::Expired
        ) {
            return Err(PortError::Conflict);
        }
        if result.is_err() {
            return Err(PortError::Unavailable);
        }
        // Acknowledged but still Received is not settled. Caller must reconcile.
        Ok(after)
    }
}

#[async_trait]
impl PaymentRail for FiberPaymentRail {
    async fn create_invoice(&self, request: InvoiceRequest) -> PortResult<Invoice> {
        // Durable intent precedes the first external side effect. The secret can
        // be recovered from the stable key + persisted ID after process failure.
        sqlx::query("INSERT INTO fiber_payments (id, trade_id, amount_shannons, payment_hash, rpc_url, currency, expiry_seconds, final_expiry_delta_ms) VALUES ($1,$2,$3,$4,$5,$6,$7,$8) ON CONFLICT DO NOTHING")
            .bind(request.payment_id.0).bind(request.trade_id.0).bind(request.amount_shannons.to_string())
            .bind(self.payment_hash(request.payment_id.0)).bind(&self.options.rpc_url).bind(&self.options.currency)
            .bind(self.options.invoice_expiry_seconds as i64).bind(self.options.final_expiry_delta_ms as i64)
            .execute(&self.pool).await.map_err(|_| PortError::Unavailable)?;
        let lock_key = request.payment_id.0.to_string();
        let mut transaction = self
            .pool
            .begin()
            .await
            .map_err(|_| PortError::Unavailable)?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(&lock_key)
            .execute(&mut *transaction)
            .await
            .map_err(|_| PortError::Unavailable)?;
        let result = self.create_invoice_locked(&mut transaction, request).await;
        if result.is_ok() {
            transaction
                .commit()
                .await
                .map_err(|_| PortError::Unavailable)?;
        }
        // Dropping an uncommitted transaction rolls back and releases the
        // transaction-level advisory lock, including task cancellation paths.
        result
    }
    async fn invoice(&self, id: PaymentId) -> PortResult<Invoice> {
        let intent = self.intent(id).await?;
        // A known local intent missing on the node is unresolved, not unpaid.
        self.lookup(&intent).await?.ok_or(PortError::Unavailable)
    }
    async fn settle(&self, id: PaymentId) -> PortResult<Invoice> {
        self.change(id, true).await
    }
    async fn cancel(&self, id: PaymentId) -> PortResult<Invoice> {
        self.change(id, false).await
    }
}
