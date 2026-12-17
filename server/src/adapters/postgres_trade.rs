//! Durable purchase workflow and outbox adapter. All operations touching both
//! entitlement and workflow lock entitlement first, then workflow/listing.
use super::postgres::{db_error, lock_entitlement};
use crate::{
    domain::{EntitlementId, EntitlementStatus, TradeId},
    ports::*,
    trade::*,
};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgConnection, PgPool};
use std::time::Duration;
use uuid::Uuid;

#[derive(Clone)]
pub struct PostgresTradeRepository {
    pool: PgPool,
    max_guest_active_trades: i32,
}
impl PostgresTradeRepository {
    pub fn new(pool: PgPool) -> Self {
        Self {
            pool,
            max_guest_active_trades: 3,
        }
    }
    pub fn with_guest_active_limit(pool: PgPool, max_guest_active_trades: u32) -> Self {
        Self {
            pool,
            max_guest_active_trades: i32::try_from(max_guest_active_trades).unwrap_or(i32::MAX),
        }
    }
}

fn milliseconds(duration: Duration) -> PortResult<i64> {
    i64::try_from(duration.as_millis()).map_err(|_| PortError::Conflict)
}

#[derive(FromRow)]
struct ListingRow {
    id: Uuid,
    entitlement_id: Uuid,
    seller_id: Uuid,
    amount: String,
    expires_at: DateTime<Utc>,
    status: String,
    expired: bool,
}
impl ListingRow {
    fn domain(&self) -> PortResult<Listing> {
        Ok(Listing {
            id: self.id,
            entitlement_id: EntitlementId(self.entitlement_id),
            seller_id: self.seller_id,
            amount_shannons: self
                .amount
                .parse::<u64>()
                .ok()
                .and_then(|v| v.try_into().ok())
                .ok_or(PortError::Unavailable)?,
            expires_at: self.expires_at,
        })
    }
}
const LISTING: &str = "SELECT id, entitlement_id, seller_id, amount_shannons::text AS amount, expires_at, status, expires_at <= clock_timestamp() AS expired FROM listings WHERE id = $1";

#[derive(FromRow)]
struct PurchaseRow {
    trade_id: Uuid,
    entitlement_id: Uuid,
    seller_id: Uuid,
    buyer_id: Uuid,
    listing_id: Uuid,
    payment_id: Uuid,
    amount: String,
    phase: String,
    invoice_address: Option<String>,
    reservation_expires_at: DateTime<Utc>,
    unresolved: bool,
    credential_id: Option<Uuid>,
    cancel_requested: bool,
    expired: bool,
}
impl PurchaseRow {
    fn domain(&self) -> PortResult<PurchaseState> {
        let phase = match self.phase.as_str() {
            "creating" => PurchasePhase::CreatingInvoice,
            "waiting" => PurchasePhase::WaitingPayment,
            "settling" => PurchasePhase::Settling,
            "completing" => PurchasePhase::Completing,
            "completed" => PurchasePhase::Completed,
            "cancelling" => PurchasePhase::Cancelling,
            "cancelled" => PurchasePhase::Cancelled,
            _ => return Err(PortError::Unavailable),
        };
        Ok(PurchaseState {
            reservation: Reservation {
                entitlement_id: EntitlementId(self.entitlement_id),
                trade_id: TradeId(self.trade_id),
                seller_id: self.seller_id,
                buyer_id: self.buyer_id,
            },
            listing_id: self.listing_id,
            payment: InvoiceRequest {
                payment_id: PaymentId(self.payment_id),
                trade_id: TradeId(self.trade_id),
                amount_shannons: self
                    .amount
                    .parse::<u64>()
                    .ok()
                    .and_then(|v| v.try_into().ok())
                    .ok_or(PortError::Unavailable)?,
            },
            phase,
            invoice_address: self.invoice_address.clone(),
            reservation_expires_at: self.reservation_expires_at,
            unresolved: self.unresolved,
            cancel_requested: self.cancel_requested,
            credential_id: self.credential_id,
        })
    }
    fn matches(&self, request: Purchase) -> PortResult<()> {
        if self.listing_id != request.listing_id
            || self.buyer_id != request.buyer_id
            || self.amount != request.expected_amount_shannons.to_string()
        {
            return Err(PortError::Conflict);
        }
        Ok(())
    }
}
const PURCHASE: &str = "SELECT c.trade_id, t.entitlement_id, t.seller_id, t.buyer_id, c.listing_id, c.payment_id, c.amount_shannons::text AS amount, c.phase, c.invoice_address, c.reservation_expires_at, c.unresolved, t.credential_id, c.cancel_requested, c.reservation_expires_at <= clock_timestamp() AS expired FROM trade_workflows c JOIN trades t ON t.id = c.trade_id WHERE c.trade_id = $1";

async fn load(connection: &mut PgConnection, id: TradeId) -> PortResult<PurchaseRow> {
    sqlx::query_as::<_, PurchaseRow>(PURCHASE)
        .bind(id.0)
        .fetch_optional(connection)
        .await
        .map_err(db_error)?
        .ok_or(PortError::NotFound)
}

async fn trade_notification(
    connection: &mut PgConnection,
    trade_id: Uuid,
    kind: &str,
    title: &str,
    body: &str,
) -> PortResult<()> {
    let dedupe = format!("trade:{trade_id}:{kind}");
    // Link-to-account locks the same guest session row. Serializing recipient
    // resolution with that operation prevents a notification from being
    // committed to the guest inbox after the link transaction has completed.
    sqlx::query_scalar::<_, Uuid>(
        "SELECT gs.id FROM trades t JOIN guest_sessions gs ON gs.id=t.buyer_id WHERE t.id=$1 FOR UPDATE OF gs",
    )
    .bind(trade_id)
    .fetch_optional(&mut *connection)
    .await
    .map_err(db_error)?;
    sqlx::query("INSERT INTO notifications (id,user_id,guest_session_id,trade_id,dedupe_key,kind,title,body,data) SELECT $1,CASE WHEN gs.id IS NULL THEN t.buyer_id ELSE gs.linked_user_id END,CASE WHEN gs.id IS NULL OR gs.linked_user_id IS NOT NULL THEN NULL ELSE gs.id END,t.id,$2,$3,$4,$5,jsonb_build_object('trade_id',t.id) FROM trades t LEFT JOIN guest_sessions gs ON gs.id=t.buyer_id WHERE t.id=$6 AND (gs.id IS NOT NULL OR EXISTS (SELECT 1 FROM users WHERE id=t.buyer_id)) ON CONFLICT (dedupe_key) WHERE dedupe_key IS NOT NULL DO NOTHING")
        .bind(Uuid::new_v4()).bind(dedupe).bind(kind).bind(title).bind(body).bind(trade_id).execute(connection).await.map_err(db_error)?;
    Ok(())
}

async fn locked_work(
    connection: &mut PgConnection,
    work: &TradeWork,
) -> PortResult<(PurchaseRow, Entitlement)> {
    let entitlement = lock_entitlement(connection, work.trade.reservation.entitlement_id).await?;
    // Lease token fences late writes after a worker has been replaced.
    let row = sqlx::query_as::<_, PurchaseRow>(&format!(
        "{PURCHASE} AND c.lease_token = $2 AND c.lease_until > clock_timestamp() FOR UPDATE OF c"
    ))
    .bind(work.trade.reservation.trade_id.0)
    .bind(work.lease_token)
    .fetch_optional(connection)
    .await
    .map_err(db_error)?
    .ok_or(PortError::Conflict)?;
    if row.domain()?.phase != work.trade.phase {
        return Err(PortError::Conflict);
    }
    Ok((row, entitlement))
}

fn check_reservation(row: &PurchaseRow, entitlement: &Entitlement) -> PortResult<()> {
    if entitlement.owner_id != row.seller_id
        || entitlement.status != EntitlementStatus::Reserved
        || entitlement.reservation != Some(row.domain()?.reservation)
    {
        return Err(PortError::Conflict);
    }
    Ok(())
}

#[async_trait]
impl TradeRepository for PostgresTradeRepository {
    async fn publish(&self, mut listing: Listing) -> PortResult<Listing> {
        // PostgreSQL timestamps have microsecond precision; canonicalize retries.
        listing.expires_at = DateTime::from_timestamp_micros(listing.expires_at.timestamp_micros())
            .ok_or(PortError::Conflict)?;
        let mut tx = self.pool.begin().await.map_err(db_error)?;
        let entitlement = lock_entitlement(&mut tx, listing.entitlement_id).await?;
        if let Some(existing) = sqlx::query_as::<_, ListingRow>(LISTING)
            .bind(listing.id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db_error)?
        {
            if existing.domain()? != listing {
                return Err(PortError::Conflict);
            }
            tx.commit().await.map_err(db_error)?;
            return Ok(listing);
        }
        if entitlement.owner_id != listing.seller_id {
            return Err(PortError::Forbidden);
        }
        if entitlement.status != EntitlementStatus::Available || entitlement.remaining_units == 0 {
            return Err(PortError::Conflict);
        }
        let result = sqlx::query("INSERT INTO listings (id, entitlement_id, seller_id, amount_shannons, expires_at, status) SELECT $1, $2, $3, $4::text::numeric, $5, 'active' WHERE $5 > clock_timestamp()")
            .bind(listing.id).bind(listing.entitlement_id.0).bind(listing.seller_id).bind(listing.amount_shannons.to_string()).bind(listing.expires_at)
            .execute(&mut *tx).await.map_err(db_error)?;
        if result.rows_affected() != 1 {
            return Err(PortError::Conflict);
        }
        tx.commit().await.map_err(db_error)?;
        Ok(listing)
    }

    async fn purchase(&self, request: Purchase, ttl: Duration) -> PortResult<PurchaseState> {
        self.purchase_for_principal(request, false, ttl).await
    }

    async fn purchase_for_principal(
        &self,
        request: Purchase,
        guest: bool,
        ttl: Duration,
    ) -> PortResult<PurchaseState> {
        let ttl = milliseconds(ttl)?;
        if ttl <= 0 {
            return Err(PortError::Conflict);
        }
        let mut tx = self.pool.begin().await.map_err(db_error)?;
        // Retry an already committed request even after its listing expires.
        if let Some(old) = sqlx::query_as::<_, PurchaseRow>(PURCHASE)
            .bind(request.trade_id.0)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db_error)?
        {
            old.matches(request)?;
            return old.domain();
        }
        let initial = sqlx::query_as::<_, ListingRow>(LISTING)
            .bind(request.listing_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db_error)?
            .ok_or(PortError::NotFound)?;
        let entitlement = lock_entitlement(&mut tx, EntitlementId(initial.entitlement_id)).await?;
        let listing = sqlx::query_as::<_, ListingRow>(&format!("{LISTING} FOR UPDATE"))
            .bind(request.listing_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db_error)?;
        // A concurrent identical request may have committed while we waited.
        if let Some(old) = sqlx::query_as::<_, PurchaseRow>(PURCHASE)
            .bind(request.trade_id.0)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db_error)?
        {
            old.matches(request)?;
            return old.domain();
        }
        if request.buyer_id == listing.seller_id {
            return Err(PortError::Forbidden);
        }
        if listing.expired
            || listing.status != "active"
            || entitlement.status != EntitlementStatus::Available
            || entitlement.remaining_units == 0
            || entitlement.owner_id != listing.seller_id
            || listing.amount != request.expected_amount_shannons.to_string()
        {
            return Err(PortError::Conflict);
        }
        let guest_active = if guest {
            Some(
                sqlx::query_scalar::<_, i32>(
                    "SELECT active_transaction_count FROM guest_sessions WHERE id=$1 AND revoked_at IS NULL AND (expires_at>clock_timestamp() OR active_transaction_count>0) FOR UPDATE",
                )
                .bind(request.buyer_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db_error)?
                .ok_or(PortError::Conflict)?,
            )
        } else {
            None
        };
        if guest_active.is_some_and(|count| count >= self.max_guest_active_trades) {
            return Err(PortError::Conflict);
        }
        sqlx::query("INSERT INTO trades (id, entitlement_id, seller_id, buyer_id, status) VALUES ($1,$2,$3,$4,'reserved')")
            .bind(request.trade_id.0).bind(listing.entitlement_id).bind(listing.seller_id).bind(request.buyer_id).execute(&mut *tx).await.map_err(db_error)?;
        sqlx::query(
            "UPDATE entitlements SET status = 'reserved', reservation_id = $2 WHERE id = $1",
        )
        .bind(listing.entitlement_id)
        .bind(request.trade_id.0)
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        sqlx::query("UPDATE listings SET status = 'reserved' WHERE id = $1")
            .bind(listing.id)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        sqlx::query("INSERT INTO trade_workflows (trade_id, listing_id, payment_id, amount_shannons, phase, reservation_expires_at) VALUES ($1,$2,$3,$4::text::numeric,'creating',LEAST($5,clock_timestamp() + $6::bigint * interval '1 millisecond'))")
            .bind(request.trade_id.0).bind(listing.id).bind(Uuid::new_v4()).bind(listing.amount).bind(listing.expires_at).bind(ttl)
            .execute(&mut *tx).await.map_err(db_error)?;
        if guest_active.is_some() {
            let pin = sqlx::query("UPDATE guest_sessions SET active_transaction_count=active_transaction_count+1,expires_at=GREATEST(expires_at,clock_timestamp()+interval '100 years') WHERE id=$1 AND revoked_at IS NULL AND (expires_at>clock_timestamp() OR active_transaction_count>0)")
                .bind(request.buyer_id)
                .execute(&mut *tx)
                .await
                .map_err(db_error)?;
            if pin.rows_affected() != 1 {
                return Err(PortError::Conflict);
            }
        }
        sqlx::query("INSERT INTO outbox_events (id, trade_id, kind, payload) VALUES ($1,$2,'reconcile_trade','{}')")
            .bind(Uuid::new_v4()).bind(request.trade_id.0).execute(&mut *tx).await.map_err(db_error)?;
        trade_notification(
            &mut tx,
            request.trade_id.0,
            "checkout_started",
            "Checkout started",
            "Your checkout is being prepared.",
        )
        .await?;
        let result = load(&mut tx, request.trade_id).await?.domain()?;
        tx.commit().await.map_err(db_error)?;
        Ok(result)
    }

    async fn get_purchase(&self, id: TradeId, actor: Uuid) -> PortResult<PurchaseState> {
        let row = sqlx::query_as::<_, PurchaseRow>(PURCHASE)
            .bind(id.0)
            .fetch_optional(&self.pool)
            .await
            .map_err(db_error)?
            .ok_or(PortError::NotFound)?;
        if actor != row.buyer_id && actor != row.seller_id {
            return Err(PortError::Forbidden);
        }
        row.domain()
    }

    async fn get_purchase_for_principal(
        &self,
        id: TradeId,
        actor: Uuid,
        guest: bool,
    ) -> PortResult<PurchaseState> {
        let is_guest: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM guest_sessions WHERE id=$1)")
                .bind(actor)
                .fetch_one(&self.pool)
                .await
                .map_err(db_error)?;
        if is_guest != guest {
            return Err(PortError::Forbidden);
        }
        self.get_purchase(id, actor).await
    }

    async fn cancel_purchase(&self, id: TradeId, buyer: Uuid) -> PortResult<PurchaseState> {
        let mut tx = self.pool.begin().await.map_err(db_error)?;
        let row = sqlx::query_as::<_, PurchaseRow>(&format!("{PURCHASE} FOR UPDATE OF c"))
            .bind(id.0)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db_error)?
            .ok_or(PortError::NotFound)?;
        if buyer != row.buyer_id {
            return Err(PortError::Forbidden);
        }
        if matches!(row.phase.as_str(), "settling" | "completing" | "completed") {
            return Err(PortError::Conflict);
        }
        sqlx::query("UPDATE trade_workflows SET cancel_requested = true, next_attempt_at = clock_timestamp() WHERE trade_id = $1")
            .bind(id.0).execute(&mut *tx).await.map_err(db_error)?;
        let mut result = row.domain()?;
        result.cancel_requested = true;
        tx.commit().await.map_err(db_error)?;
        Ok(result)
    }

    async fn cancel_purchase_for_principal(
        &self,
        id: TradeId,
        buyer: Uuid,
        guest: bool,
    ) -> PortResult<PurchaseState> {
        let is_guest: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM guest_sessions WHERE id=$1)")
                .bind(buyer)
                .fetch_one(&self.pool)
                .await
                .map_err(db_error)?;
        if is_guest != guest {
            return Err(PortError::Forbidden);
        }
        self.cancel_purchase(id, buyer).await
    }

    async fn claim(&self, lease: Duration) -> PortResult<Option<TradeWork>> {
        let duration = milliseconds(lease)?;
        if duration <= 0 {
            return Err(PortError::Conflict);
        }
        let mut tx = self.pool.begin().await.map_err(db_error)?;
        let id = sqlx::query_scalar::<_, Uuid>("SELECT c.trade_id FROM trade_workflows c JOIN outbox_events o ON o.trade_id = c.trade_id AND o.kind = 'reconcile_trade' AND o.published_at IS NULL WHERE c.phase NOT IN ('completed','cancelled') AND c.next_attempt_at <= statement_timestamp() AND (c.lease_until IS NULL OR c.lease_until <= clock_timestamp()) ORDER BY c.next_attempt_at, c.trade_id FOR UPDATE OF c SKIP LOCKED LIMIT 1")
            .fetch_optional(&mut *tx).await.map_err(db_error)?;
        let Some(id) = id else {
            return Ok(None);
        };
        let token = Uuid::new_v4();
        sqlx::query("UPDATE trade_workflows SET lease_token = $2, lease_until = clock_timestamp() + $3::bigint * interval '1 millisecond', attempts = attempts + 1 WHERE trade_id = $1")
            .bind(id).bind(token).bind(duration).execute(&mut *tx).await.map_err(db_error)?;
        let trade = load(&mut tx, TradeId(id)).await?.domain()?;
        tx.commit().await.map_err(db_error)?;
        Ok(Some(TradeWork {
            trade,
            lease_token: token,
        }))
    }

    async fn observe(
        &self,
        work: &TradeWork,
        invoice: Invoice,
        retry_after: Duration,
    ) -> PortResult<()> {
        let mut tx = self.pool.begin().await.map_err(db_error)?;
        let (row, entitlement) = locked_work(&mut tx, work).await?;
        check_reservation(&row, &entitlement)?;
        if row.domain()?.payment != invoice.request
            || invoice.payment_request.is_empty()
            || row
                .invoice_address
                .as_ref()
                .is_some_and(|address| address != &invoice.payment_request)
        {
            return Err(PortError::Conflict);
        }
        let next = match invoice.status {
            InvoiceStatus::Settled => "completing",
            InvoiceStatus::Cancelled | InvoiceStatus::Expired => "cancelled",
            InvoiceStatus::Open | InvoiceStatus::Received => match row.phase.as_str() {
                "creating" | "waiting" => {
                    if row.cancel_requested || row.expired {
                        "cancelling"
                    } else if invoice.status == InvoiceStatus::Received {
                        "settling"
                    } else {
                        "waiting"
                    }
                }
                "cancelling" => "cancelling",
                "settling" if invoice.status == InvoiceStatus::Received => "settling",
                _ => return Err(PortError::Unavailable),
            },
        };
        if next == "cancelled" {
            sqlx::query(
                "UPDATE entitlements SET status = 'available', reservation_id = NULL WHERE id = $1",
            )
            .bind(row.entitlement_id)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
            sqlx::query("UPDATE trades SET status = 'released' WHERE id = $1")
                .bind(row.trade_id)
                .execute(&mut *tx)
                .await
                .map_err(db_error)?;
            sqlx::query("UPDATE listings SET status = 'active' WHERE id = $1")
                .bind(row.listing_id)
                .execute(&mut *tx)
                .await
                .map_err(db_error)?;
            sqlx::query("UPDATE outbox_events SET published_at = clock_timestamp() WHERE trade_id = $1 AND kind = 'reconcile_trade'")
                .bind(row.trade_id).execute(&mut *tx).await.map_err(db_error)?;
            sqlx::query("UPDATE guest_sessions SET active_transaction_count=active_transaction_count-1,expires_at=CASE WHEN active_transaction_count>1 THEN expires_at ELSE GREATEST(clock_timestamp()+interval '30 days',last_meaningful_activity_at+interval '7 days',LEAST(last_meaningful_activity_at+interval '90 days',last_meaningful_activity_at+interval '7 days'+LEAST(activity_score+consistency_score,83)*interval '1 day')) END WHERE id=$1 AND revoked_at IS NULL AND active_transaction_count>0")
                .bind(row.buyer_id).execute(&mut *tx).await.map_err(db_error)?;
        }
        sqlx::query("UPDATE trade_workflows SET phase = $2, invoice_address = $3, unresolved = false, lease_token = NULL, lease_until = NULL, next_attempt_at = clock_timestamp() + $4::bigint * interval '1 millisecond' WHERE trade_id = $1")
            .bind(row.trade_id).bind(next).bind(invoice.payment_request).bind(milliseconds(retry_after)?).execute(&mut *tx).await.map_err(db_error)?;
        if matches!(
            invoice.status,
            InvoiceStatus::Received | InvoiceStatus::Settled
        ) {
            trade_notification(
                &mut tx,
                row.trade_id,
                "payment_received",
                "Payment received",
                "Your checkout payment was received.",
            )
            .await?;
        }
        if next == "waiting" {
            trade_notification(
                &mut tx,
                row.trade_id,
                "payment_required",
                "Payment ready",
                "Your checkout payment request is ready.",
            )
            .await?;
        }
        if next == "cancelled" {
            trade_notification(
                &mut tx,
                row.trade_id,
                "checkout_cancelled",
                "Checkout cancelled",
                "Your checkout was cancelled.",
            )
            .await?;
        }
        tx.commit().await.map_err(db_error)?;
        Ok(())
    }

    async fn finish(&self, work: &TradeWork) -> PortResult<()> {
        let mut tx = self.pool.begin().await.map_err(db_error)?;
        let (row, entitlement) = locked_work(&mut tx, work).await?;
        if row.phase != "completing" {
            return Err(PortError::Conflict);
        }
        check_reservation(&row, &entitlement)?;
        let credential_id = Uuid::new_v4();
        sqlx::query("UPDATE credentials SET active = false WHERE entitlement_id = $1 AND active")
            .bind(row.entitlement_id)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        sqlx::query(
            "INSERT INTO credentials (id, entitlement_id, owner_id, active) VALUES ($1,$2,$3,true)",
        )
        .bind(credential_id)
        .bind(row.entitlement_id)
        .bind(row.buyer_id)
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        let updated = sqlx::query("UPDATE entitlements SET owner_id = $2, status = 'sold', remaining_units = remaining_units - 1, reservation_id = NULL WHERE id = $1 AND remaining_units > 0")
            .bind(row.entitlement_id).bind(row.buyer_id).execute(&mut *tx).await.map_err(db_error)?;
        if updated.rows_affected() != 1 {
            return Err(PortError::Conflict);
        }
        sqlx::query("UPDATE trades SET status = 'completed', credential_id = $2 WHERE id = $1")
            .bind(row.trade_id)
            .bind(credential_id)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        sqlx::query("UPDATE listings SET status = 'sold' WHERE id = $1")
            .bind(row.listing_id)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        sqlx::query("INSERT INTO outbox_events (id, trade_id, kind, payload) VALUES ($1,$2,'entitlement_transferred',$3)")
            .bind(Uuid::new_v4()).bind(row.trade_id).bind(serde_json::json!({"entitlement_id":row.entitlement_id,"owner_id":row.buyer_id,"credential_id":credential_id}))
            .execute(&mut *tx).await.map_err(db_error)?;
        sqlx::query("UPDATE trade_workflows SET phase = 'completed', unresolved = false, lease_token = NULL, lease_until = NULL WHERE trade_id = $1")
            .bind(row.trade_id).execute(&mut *tx).await.map_err(db_error)?;
        trade_notification(
            &mut tx,
            row.trade_id,
            "checkout_completed",
            "Checkout complete",
            "Your Pass is ready.",
        )
        .await?;
        sqlx::query("UPDATE guest_sessions SET active_transaction_count=active_transaction_count-1,expires_at=CASE WHEN active_transaction_count>1 THEN expires_at ELSE GREATEST(clock_timestamp()+interval '30 days',last_meaningful_activity_at+interval '7 days',LEAST(last_meaningful_activity_at+interval '90 days',last_meaningful_activity_at+interval '7 days'+LEAST(activity_score+consistency_score,83)*interval '1 day')) END WHERE id=$1 AND revoked_at IS NULL AND active_transaction_count>0")
            .bind(row.buyer_id).execute(&mut *tx).await.map_err(db_error)?;
        sqlx::query("UPDATE outbox_events SET published_at = clock_timestamp() WHERE trade_id = $1 AND kind = 'reconcile_trade'")
            .bind(row.trade_id).execute(&mut *tx).await.map_err(db_error)?;
        tx.commit().await.map_err(db_error)?;
        Ok(())
    }

    async fn retry(&self, work: &TradeWork, retry_after: Duration) -> PortResult<()> {
        let mut tx = self.pool.begin().await.map_err(db_error)?;
        let result = sqlx::query("UPDATE trade_workflows SET unresolved = true, next_attempt_at = clock_timestamp() + $3::bigint * interval '1 millisecond', lease_token = NULL, lease_until = NULL WHERE trade_id = $1 AND lease_token = $2")
            .bind(work.trade.reservation.trade_id.0).bind(work.lease_token).bind(milliseconds(retry_after)?).execute(&mut *tx).await.map_err(db_error)?;
        if result.rows_affected() != 1 {
            return Err(PortError::Conflict);
        }
        trade_notification(
            &mut tx,
            work.trade.reservation.trade_id.0,
            "checkout_unresolved",
            "Payment needs checking",
            "We are still checking your checkout. Please try again shortly.",
        )
        .await?;
        tx.commit().await.map_err(db_error)?;
        Ok(())
    }
}
