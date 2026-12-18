//! PostgreSQL implementation of the entitlement and credential storage ports.
//! Every mutation locks the entitlement first; trade IDs are durable retry keys.
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgConnection, PgPool};
use uuid::Uuid;

use crate::{
    domain::{EntitlementId, EntitlementStatus},
    marketplace::MerchantOfferStore,
    ports::*,
    trade::Listing,
};

#[derive(Clone)]
pub struct PostgresStore {
    pool: PgPool,
}

pub(super) fn db_error(error: sqlx::Error) -> PortError {
    if let sqlx::Error::Database(ref db) = error {
        if db.is_unique_violation() || matches!(db.code().as_deref(), Some("40001" | "40P01")) {
            return PortError::Conflict;
        }
    }
    // Do not log query parameters, credentials, or connection strings.
    tracing::error!(error_kind = ?std::mem::discriminant(&error), "PostgreSQL store operation failed");
    PortError::Unavailable
}

#[derive(FromRow)]
struct EntitlementRow {
    id: Uuid,
    owner_id: Uuid,
    status: String,
    reservation_id: Option<Uuid>,
    seller_id: Option<Uuid>,
    buyer_id: Option<Uuid>,
    unit: String,
    remaining_units: i64,
}

impl EntitlementRow {
    fn domain(self) -> PortResult<Entitlement> {
        let status = match self.status.as_str() {
            "available" => EntitlementStatus::Available,
            "reserved" => EntitlementStatus::Reserved,
            "sold" => EntitlementStatus::Sold,
            "redeemed" => EntitlementStatus::Redeemed,
            _ => return Err(PortError::Unavailable),
        };
        let reservation = match self.reservation_id {
            Some(id) => Some(Reservation {
                entitlement_id: EntitlementId(self.id),
                trade_id: crate::domain::TradeId(id),
                seller_id: self.seller_id.ok_or(PortError::Unavailable)?,
                buyer_id: self.buyer_id.ok_or(PortError::Unavailable)?,
            }),
            None => None,
        };
        let remaining_units = self
            .remaining_units
            .try_into()
            .map_err(|_| PortError::Unavailable)?;
        Ok(Entitlement {
            id: EntitlementId(self.id),
            owner_id: self.owner_id,
            status,
            reservation,
            unit: self.unit,
            remaining_units,
        })
    }
}

#[derive(FromRow)]
struct TradeRow {
    entitlement_id: Uuid,
    seller_id: Uuid,
    buyer_id: Uuid,
    status: String,
    credential_id: Option<Uuid>,
}

impl TradeRow {
    fn check(&self, request: Reservation) -> PortResult<()> {
        if self.entitlement_id != request.entitlement_id.0
            || self.seller_id != request.seller_id
            || self.buyer_id != request.buyer_id
        {
            return Err(PortError::Conflict);
        }
        Ok(())
    }
}

#[derive(FromRow)]
struct CredentialRow {
    id: Uuid,
    entitlement_id: Uuid,
    owner_id: Uuid,
    active: bool,
}
impl From<CredentialRow> for Credential {
    fn from(row: CredentialRow) -> Self {
        Self {
            id: row.id,
            entitlement_id: EntitlementId(row.entitlement_id),
            owner_id: row.owner_id,
            active: row.active,
        }
    }
}

const ENTITLEMENT: &str = "SELECT e.id, e.owner_id, e.status, e.reservation_id, t.seller_id, t.buyer_id, e.unit, e.remaining_units FROM entitlements e LEFT JOIN trades t ON t.id = e.reservation_id WHERE e.id = $1";

pub(super) async fn lock_entitlement(
    connection: &mut PgConnection,
    id: EntitlementId,
) -> PortResult<Entitlement> {
    // Read the join in a fresh READ COMMITTED statement after acquiring the lock.
    // A join evaluated before waiting could miss a newly committed reservation.
    sqlx::query_scalar::<_, Uuid>("SELECT id FROM entitlements WHERE id = $1 FOR UPDATE")
        .bind(id.0)
        .fetch_optional(&mut *connection)
        .await
        .map_err(db_error)?
        .ok_or(PortError::NotFound)?;
    sqlx::query_as::<_, EntitlementRow>(ENTITLEMENT)
        .bind(id.0)
        .fetch_optional(connection)
        .await
        .map_err(db_error)?
        .ok_or(PortError::NotFound)?
        .domain()
}

async fn trade(
    connection: &mut PgConnection,
    request: Reservation,
) -> PortResult<Option<TradeRow>> {
    let row = sqlx::query_as::<_, TradeRow>("SELECT entitlement_id, seller_id, buyer_id, status, credential_id FROM trades WHERE id = $1")
        .bind(request.trade_id.0).fetch_optional(connection).await.map_err(db_error)?;
    if let Some(row) = &row {
        row.check(request)?;
    }
    Ok(row)
}

impl PostgresStore {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Provision an already-authorized entitlement and its credential together.
    /// Exact retries return the original credential; this is not merchant verification.
    pub async fn create_available(
        &self,
        id: EntitlementId,
        owner_id: Uuid,
    ) -> PortResult<Credential> {
        let mut tx = self.pool.begin().await.map_err(db_error)?;
        sqlx::query("INSERT INTO entitlements (id, owner_id, status) VALUES ($1, $2, 'available') ON CONFLICT (id) DO NOTHING")
            .bind(id.0).bind(owner_id).execute(&mut *tx).await.map_err(db_error)?;
        let current = lock_entitlement(&mut tx, id).await?;
        if current.owner_id != owner_id || current.status != EntitlementStatus::Available {
            return Err(PortError::Conflict);
        }
        if current.remaining_units == 0 {
            return Err(PortError::Conflict);
        }
        let existing = sqlx::query_as::<_, CredentialRow>("SELECT id, entitlement_id, owner_id, active FROM credentials WHERE entitlement_id = $1 AND active")
            .bind(id.0).fetch_optional(&mut *tx).await.map_err(db_error)?;
        let credential = match existing {
            Some(row) => row.into(),
            None => {
                let id_credential = Uuid::new_v4();
                sqlx::query("INSERT INTO credentials (id, entitlement_id, owner_id, active) VALUES ($1, $2, $3, true)")
                    .bind(id_credential).bind(id.0).bind(owner_id).execute(&mut *tx).await.map_err(db_error)?;
                Credential {
                    id: id_credential,
                    entitlement_id: id,
                    owner_id,
                    active: true,
                }
            }
        };
        tx.commit().await.map_err(db_error)?;
        Ok(credential)
    }
}

fn offer_timestamp(value: Option<&String>) -> PortResult<Option<DateTime<Utc>>> {
    value
        .map(|value| {
            DateTime::parse_from_rfc3339(value)
                .map(|value| value.with_timezone(&Utc))
                .map_err(|_| PortError::Conflict)
        })
        .transpose()
}

#[async_trait]
impl MerchantOfferStore for PostgresStore {
    async fn create(&self, draft: crate::marketplace::MerchantOfferDraft) -> PortResult<Listing> {
        let remaining = i64::try_from(draft.remaining_units).map_err(|_| PortError::Conflict)?;
        let merchant = draft
            .metadata
            .merchant
            .as_ref()
            .map(serde_json::to_value)
            .transpose()
            .map_err(|_| PortError::Conflict)?;
        let categories =
            serde_json::to_value(&draft.metadata.categories).map_err(|_| PortError::Conflict)?;
        let start = offer_timestamp(draft.metadata.redemption_start_at.as_ref())?;
        let end = offer_timestamp(draft.metadata.redemption_end_at.as_ref())?;
        let mut tx = self.pool.begin().await.map_err(db_error)?;

        if let Some(existing) = sqlx::query_as::<_, (Uuid, Uuid, Uuid, String, DateTime<Utc>, String, i64)>(
            "SELECT l.id,l.entitlement_id,l.seller_id,l.amount_shannons::text,l.expires_at,e.unit,e.remaining_units FROM listings l JOIN entitlements e ON e.id=l.entitlement_id WHERE l.id=$1 FOR UPDATE",
        )
        .bind(draft.listing.id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db_error)?
        {
            if existing.1 != draft.listing.entitlement_id.0
                || existing.2 != draft.listing.seller_id
                || existing.3 != draft.listing.amount_shannons.to_string()
                || existing.4 != draft.listing.expires_at
                || existing.5 != draft.unit
                || existing.6 != remaining
            {
                return Err(PortError::Conflict);
            }
            tx.commit().await.map_err(db_error)?;
            return Ok(Listing {
                id: existing.0,
                entitlement_id: EntitlementId(existing.1),
                seller_id: existing.2,
                amount_shannons: existing
                    .3
                    .parse::<u64>()
                    .ok()
                    .and_then(|value| value.try_into().ok())
                    .ok_or(PortError::Unavailable)?,
                expires_at: existing.4,
            });
        }

        sqlx::query("INSERT INTO entitlements (id,owner_id,status,unit,remaining_units) VALUES ($1,$2,'available',$3,$4)")
            .bind(draft.listing.entitlement_id.0)
            .bind(draft.listing.seller_id)
            .bind(&draft.unit)
            .bind(remaining)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        let credential_id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO credentials (id,entitlement_id,owner_id,active) VALUES ($1,$2,$3,true)",
        )
        .bind(credential_id)
        .bind(draft.listing.entitlement_id.0)
        .bind(draft.listing.seller_id)
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        sqlx::query("INSERT INTO listings (id,entitlement_id,seller_id,amount_shannons,expires_at,status) VALUES ($1,$2,$3,$4::text::numeric,$5,'active')")
            .bind(draft.listing.id)
            .bind(draft.listing.entitlement_id.0)
            .bind(draft.listing.seller_id)
            .bind(draft.listing.amount_shannons.to_string())
            .bind(draft.listing.expires_at)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        sqlx::query("INSERT INTO offer_metadata_versions (listing_id,version,title,description,merchant_id,merchant,city,currency,categories,redemption_instructions,restrictions,redemption_start_at,redemption_end_at) VALUES ($1,1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12)")
            .bind(draft.listing.id)
            .bind(&draft.metadata.title)
            .bind(&draft.metadata.description)
            .bind(draft.metadata.merchant_id)
            .bind(merchant)
            .bind(&draft.metadata.city)
            .bind(&draft.metadata.currency)
            .bind(categories)
            .bind(&draft.metadata.redemption)
            .bind(&draft.metadata.restrictions)
            .bind(start)
            .bind(end)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        tx.commit().await.map_err(db_error)?;
        Ok(draft.listing)
    }
}

#[async_trait]
impl EntitlementStore for PostgresStore {
    async fn get(&self, id: EntitlementId) -> PortResult<Entitlement> {
        sqlx::query_as::<_, EntitlementRow>(ENTITLEMENT)
            .bind(id.0)
            .fetch_optional(&self.pool)
            .await
            .map_err(db_error)?
            .ok_or(PortError::NotFound)?
            .domain()
    }

    async fn reserve(&self, request: Reservation) -> PortResult<Entitlement> {
        if request.seller_id == request.buyer_id {
            return Err(PortError::Forbidden);
        }
        let mut tx = self.pool.begin().await.map_err(db_error)?;
        let mut current = lock_entitlement(&mut tx, request.entitlement_id).await?;
        if let Some(old) = trade(&mut tx, request).await? {
            if old.status == "reserved" && current.reservation == Some(request) {
                tx.commit().await.map_err(db_error)?;
                return Ok(current);
            }
            return Err(PortError::Conflict);
        }
        if current.owner_id != request.seller_id {
            return Err(PortError::Forbidden);
        }
        if current.status != EntitlementStatus::Available || current.remaining_units == 0 {
            return Err(PortError::Conflict);
        }
        sqlx::query("INSERT INTO trades (id, entitlement_id, seller_id, buyer_id, status) VALUES ($1, $2, $3, $4, 'reserved')")
            .bind(request.trade_id.0).bind(request.entitlement_id.0).bind(request.seller_id).bind(request.buyer_id)
            .execute(&mut *tx).await.map_err(db_error)?;
        sqlx::query(
            "UPDATE entitlements SET status = 'reserved', reservation_id = $2 WHERE id = $1",
        )
        .bind(request.entitlement_id.0)
        .bind(request.trade_id.0)
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        tx.commit().await.map_err(db_error)?;
        current.status = EntitlementStatus::Reserved;
        current.reservation = Some(request);
        Ok(current)
    }

    async fn release(&self, request: Reservation) -> PortResult<()> {
        let mut tx = self.pool.begin().await.map_err(db_error)?;
        let current = lock_entitlement(&mut tx, request.entitlement_id).await?;
        // Managed purchases must use the workflow transaction so a low-level
        // caller cannot release or transfer around its payment decision.
        let managed: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM trade_workflows WHERE trade_id = $1)")
                .bind(request.trade_id.0)
                .fetch_one(&mut *tx)
                .await
                .map_err(db_error)?;
        if managed {
            return Err(PortError::Conflict);
        }
        let old = trade(&mut tx, request).await?.ok_or(PortError::Conflict)?;
        if old.status == "released" {
            tx.commit().await.map_err(db_error)?;
            return Ok(());
        }
        if old.status != "reserved" || current.reservation != Some(request) {
            return Err(PortError::Conflict);
        }
        sqlx::query(
            "UPDATE entitlements SET status = 'available', reservation_id = NULL WHERE id = $1",
        )
        .bind(request.entitlement_id.0)
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        sqlx::query("UPDATE trades SET status = 'released' WHERE id = $1")
            .bind(request.trade_id.0)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        tx.commit().await.map_err(db_error)?;
        Ok(())
    }

    async fn complete_transfer(&self, request: Reservation) -> PortResult<Credential> {
        let mut tx = self.pool.begin().await.map_err(db_error)?;
        let current = lock_entitlement(&mut tx, request.entitlement_id).await?;
        // Managed purchases must use the workflow transaction so a low-level
        // caller cannot release or transfer around its payment decision.
        let managed: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM trade_workflows WHERE trade_id = $1)")
                .bind(request.trade_id.0)
                .fetch_one(&mut *tx)
                .await
                .map_err(db_error)?;
        if managed {
            return Err(PortError::Conflict);
        }
        let old = trade(&mut tx, request).await?.ok_or(PortError::Conflict)?;
        if old.status == "completed" {
            let credential = Credential {
                id: old.credential_id.ok_or(PortError::Unavailable)?,
                entitlement_id: request.entitlement_id,
                owner_id: request.buyer_id,
                active: true,
            };
            tx.commit().await.map_err(db_error)?;
            return Ok(credential); // Original issuance snapshot, as specified by the port.
        }
        if old.status != "reserved"
            || current.reservation != Some(request)
            || current.status != EntitlementStatus::Reserved
        {
            return Err(PortError::Conflict);
        }
        let credential = Credential {
            id: Uuid::new_v4(),
            entitlement_id: request.entitlement_id,
            owner_id: request.buyer_id,
            active: true,
        };
        sqlx::query("UPDATE credentials SET active = false WHERE entitlement_id = $1 AND active")
            .bind(request.entitlement_id.0)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        sqlx::query("INSERT INTO credentials (id, entitlement_id, owner_id, active) VALUES ($1, $2, $3, true)")
            .bind(credential.id).bind(request.entitlement_id.0).bind(request.buyer_id).execute(&mut *tx).await.map_err(db_error)?;
        let updated = sqlx::query("UPDATE entitlements SET owner_id = $2, status = 'sold', remaining_units = remaining_units - 1, reservation_id = NULL WHERE id = $1 AND remaining_units > 0")
            .bind(request.entitlement_id.0).bind(request.buyer_id).execute(&mut *tx).await.map_err(db_error)?;
        if updated.rows_affected() != 1 {
            return Err(PortError::Conflict);
        }
        sqlx::query("UPDATE trades SET status = 'completed', credential_id = $2 WHERE id = $1")
            .bind(request.trade_id.0)
            .bind(credential.id)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        sqlx::query("INSERT INTO outbox_events (id, trade_id, kind, payload) VALUES ($1, $2, 'entitlement_transferred', $3)")
            .bind(Uuid::new_v4()).bind(request.trade_id.0)
            .bind(serde_json::json!({"entitlement_id": request.entitlement_id.0, "owner_id": request.buyer_id, "credential_id": credential.id}))
            .execute(&mut *tx).await.map_err(db_error)?;
        tx.commit().await.map_err(db_error)?;
        Ok(credential)
    }
}

#[async_trait]
impl CredentialStore for PostgresStore {
    async fn credential(&self, id: Uuid) -> PortResult<Credential> {
        sqlx::query_as::<_, CredentialRow>(
            "SELECT id, entitlement_id, owner_id, active FROM credentials WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(db_error)?
        .map(Into::into)
        .ok_or(PortError::NotFound)
    }

    async fn redeem(&self, id: Uuid, owner_id: Uuid) -> PortResult<()> {
        let mut tx = self.pool.begin().await.map_err(db_error)?;
        // Read immutable identity first, then lock entitlement before credential
        // to use the same lock order as transfer and avoid deadlocks.
        let entitlement_id: Uuid =
            sqlx::query_scalar("SELECT entitlement_id FROM credentials WHERE id = $1")
                .bind(id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db_error)?
                .ok_or(PortError::NotFound)?;
        let current = lock_entitlement(&mut tx, EntitlementId(entitlement_id)).await?;
        let credential = sqlx::query_as::<_, CredentialRow>(
            "SELECT id, entitlement_id, owner_id, active FROM credentials WHERE id = $1 FOR UPDATE",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db_error)?;
        if credential.owner_id != owner_id {
            return Err(PortError::Forbidden);
        }
        if !credential.active
            || current.owner_id != owner_id
            || !matches!(
                current.status,
                EntitlementStatus::Available | EntitlementStatus::Sold
            )
        {
            return Err(PortError::Conflict);
        }
        sqlx::query("UPDATE credentials SET active = false WHERE id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        sqlx::query("UPDATE entitlements SET status = 'redeemed' WHERE id = $1")
            .bind(entitlement_id)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        sqlx::query(
            "INSERT INTO redemptions (credential_id, entitlement_id, owner_id) VALUES ($1, $2, $3)",
        )
        .bind(id)
        .bind(entitlement_id)
        .bind(owner_id)
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        tx.commit().await.map_err(db_error)?;
        Ok(())
    }

    async fn redeem_entitlement(
        &self,
        entitlement_id: EntitlementId,
        owner_id: Uuid,
    ) -> PortResult<()> {
        let mut tx = self.pool.begin().await.map_err(db_error)?;
        let current = lock_entitlement(&mut tx, entitlement_id).await?;
        if current.owner_id != owner_id
            || !matches!(
                current.status,
                EntitlementStatus::Available | EntitlementStatus::Sold
            )
        {
            return if current.owner_id != owner_id {
                Err(PortError::Forbidden)
            } else {
                Err(PortError::Conflict)
            };
        }
        let credential = sqlx::query_as::<_, CredentialRow>(
            "SELECT id, entitlement_id, owner_id, active FROM credentials WHERE entitlement_id = $1 AND owner_id = $2 AND active FOR UPDATE",
        )
        .bind(entitlement_id.0)
        .bind(owner_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db_error)?
        .ok_or(PortError::Conflict)?;
        sqlx::query("UPDATE credentials SET active = false WHERE id = $1")
            .bind(credential.id)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        sqlx::query("UPDATE entitlements SET status = 'redeemed' WHERE id = $1")
            .bind(entitlement_id.0)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        sqlx::query(
            "INSERT INTO redemptions (credential_id, entitlement_id, owner_id) VALUES ($1, $2, $3)",
        )
        .bind(credential.id)
        .bind(entitlement_id.0)
        .bind(owner_id)
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        tx.commit().await.map_err(db_error)?;
        Ok(())
    }
}
