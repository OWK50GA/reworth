use super::postgres::db_error;
use crate::{
    domain::{EntitlementId, EntitlementStatus},
    marketplace::*,
    ports::*,
    trade::Listing,
};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

pub struct PostgresMarketplaceRead {
    pool: PgPool,
}
impl PostgresMarketplaceRead {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}
#[derive(FromRow)]
struct EntitlementRow {
    id: Uuid,
    status: String,
    unit: String,
    remaining_units: i64,
}
impl EntitlementRow {
    fn domain(self) -> PortResult<OwnedEntitlement> {
        let status = match self.status.as_str() {
            "available" => EntitlementStatus::Available,
            "reserved" => EntitlementStatus::Reserved,
            "sold" => EntitlementStatus::Sold,
            "redeemed" => EntitlementStatus::Redeemed,
            _ => return Err(PortError::Unavailable),
        };
        Ok(OwnedEntitlement {
            id: EntitlementId(self.id),
            status,
            pass: crate::marketplace::UnitPass {
                kind: "unit_based",
                unit: self.unit,
                remaining: self
                    .remaining_units
                    .try_into()
                    .map_err(|_| PortError::Unavailable)?,
            },
        })
    }
}
#[derive(FromRow)]
struct ListingRow {
    id: Uuid,
    entitlement_id: Uuid,
    seller_id: Uuid,
    amount: String,
    expires_at: DateTime<Utc>,
}
impl ListingRow {
    fn domain(self) -> PortResult<Listing> {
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
const AVAILABLE: &str = "SELECT l.id,l.entitlement_id,l.seller_id,l.amount_shannons::text AS amount,l.expires_at FROM listings l JOIN entitlements e ON e.id=l.entitlement_id WHERE l.status='active' AND l.expires_at>clock_timestamp() AND e.status='available' AND e.remaining_units>0 AND e.owner_id=l.seller_id";

#[async_trait]
impl MarketplaceRead for PostgresMarketplaceRead {
    async fn entitlements(
        &self,
        owner: Uuid,
        page: PageRequest,
    ) -> PortResult<Page<OwnedEntitlement>> {
        let page = PageRequest::new(page.after, page.limit)?;
        let mut rows=sqlx::query_as::<_,EntitlementRow>("SELECT id,status,unit,remaining_units FROM entitlements WHERE owner_id=$1 AND ($2::uuid IS NULL OR id>$2) ORDER BY id LIMIT $3")
            .bind(owner).bind(page.after).bind(i64::from(page.limit)+1).fetch_all(&self.pool).await.map_err(db_error)?;
        let more = rows.len() > usize::from(page.limit);
        rows.truncate(usize::from(page.limit));
        let next_cursor = if more {
            rows.last().map(|row| row.id)
        } else {
            None
        };
        Ok(Page {
            items: rows
                .into_iter()
                .map(EntitlementRow::domain)
                .collect::<PortResult<_>>()?,
            next_cursor,
        })
    }
    async fn entitlement(&self, id: EntitlementId, owner: Uuid) -> PortResult<OwnedEntitlement> {
        sqlx::query_as::<_, EntitlementRow>(
            "SELECT id,status,unit,remaining_units FROM entitlements WHERE id=$1 AND owner_id=$2",
        )
        .bind(id.0)
        .bind(owner)
        .fetch_optional(&self.pool)
        .await
        .map_err(db_error)?
        .ok_or(PortError::NotFound)?
        .domain()
    }
    async fn listings(&self, page: PageRequest) -> PortResult<Page<Listing>> {
        let page = PageRequest::new(page.after, page.limit)?;
        let mut rows = sqlx::query_as::<_, ListingRow>(&format!(
            "{AVAILABLE} AND ($1::uuid IS NULL OR l.id>$1) ORDER BY l.id LIMIT $2"
        ))
        .bind(page.after)
        .bind(i64::from(page.limit) + 1)
        .fetch_all(&self.pool)
        .await
        .map_err(db_error)?;
        let more = rows.len() > usize::from(page.limit);
        rows.truncate(usize::from(page.limit));
        let next_cursor = if more {
            rows.last().map(|row| row.id)
        } else {
            None
        };
        Ok(Page {
            items: rows
                .into_iter()
                .map(ListingRow::domain)
                .collect::<PortResult<_>>()?,
            next_cursor,
        })
    }
    async fn listing(&self, id: Uuid) -> PortResult<Listing> {
        sqlx::query_as::<_, ListingRow>(&format!("{AVAILABLE} AND l.id=$1"))
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(db_error)?
            .ok_or(PortError::NotFound)?
            .domain()
    }
    async fn unit_pass(&self, entitlement_id: EntitlementId) -> PortResult<UnitPass> {
        let (unit, remaining_units) = sqlx::query_as::<_, (String, i64)>(
            "SELECT unit,remaining_units FROM entitlements WHERE id=$1",
        )
        .bind(entitlement_id.0)
        .fetch_optional(&self.pool)
        .await
        .map_err(db_error)?
        .ok_or(PortError::NotFound)?;
        Ok(UnitPass {
            kind: "unit_based",
            unit,
            remaining: remaining_units
                .try_into()
                .map_err(|_| PortError::Unavailable)?,
        })
    }
}
