use crate::offer::{OfferMetadata, OfferMetadataStore};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

pub struct PostgresOfferMetadataStore {
    pool: PgPool,
}
impl PostgresOfferMetadataStore {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(FromRow)]
struct Row {
    listing_id: Uuid,
    version: i32,
    title: Option<String>,
    merchant_id: Option<Uuid>,
    city: Option<String>,
    currency: Option<String>,
    categories: serde_json::Value,
    redemption_start_at: Option<DateTime<Utc>>,
    redemption_end_at: Option<DateTime<Utc>>,
}

fn domain(row: Row) -> Result<OfferMetadata, String> {
    Ok(OfferMetadata {
        listing_id: row.listing_id,
        version: row.version,
        title: row.title,
        merchant_id: row.merchant_id,
        city: row.city,
        currency: row.currency,
        categories: serde_json::from_value(row.categories)
            .map_err(|_| "invalid metadata categories".to_owned())?,
        redemption_start_at: row.redemption_start_at.map(|v| v.to_rfc3339()),
        redemption_end_at: row.redemption_end_at.map(|v| v.to_rfc3339()),
    })
}
fn timestamp(value: Option<&String>) -> Result<Option<DateTime<Utc>>, String> {
    value
        .map(|v| {
            DateTime::parse_from_rfc3339(v)
                .map(|v| v.with_timezone(&Utc))
                .map_err(|_| "metadata redemption timestamps must be RFC3339".to_owned())
        })
        .transpose()
}

#[async_trait]
impl OfferMetadataStore for PostgresOfferMetadataStore {
    async fn current(&self, listing_id: Uuid) -> Result<Option<OfferMetadata>, String> {
        sqlx::query_as::<_, Row>("SELECT DISTINCT ON (listing_id) listing_id,version,title,merchant_id,city,currency,categories,redemption_start_at,redemption_end_at FROM offer_metadata_versions WHERE listing_id=$1 ORDER BY listing_id,version DESC")
            .bind(listing_id).fetch_optional(&self.pool).await.map_err(|_| "offer metadata unavailable".to_owned())?.map(domain).transpose()
    }
    async fn version(
        &self,
        listing_id: Uuid,
        version: i32,
    ) -> Result<Option<OfferMetadata>, String> {
        sqlx::query_as::<_, Row>("SELECT listing_id,version,title,merchant_id,city,currency,categories,redemption_start_at,redemption_end_at FROM offer_metadata_versions WHERE listing_id=$1 AND version=$2")
            .bind(listing_id)
            .bind(version)
            .fetch_optional(&self.pool)
            .await
            .map_err(|_| "offer metadata unavailable".to_owned())?
            .map(domain)
            .transpose()
    }
    async fn append(&self, metadata: OfferMetadata) -> Result<OfferMetadata, String> {
        if metadata.version < 1 {
            return Err("metadata version must be positive".into());
        }
        let categories = serde_json::to_value(&metadata.categories)
            .map_err(|_| "invalid metadata categories".to_owned())?;
        sqlx::query("INSERT INTO offer_metadata_versions (listing_id,version,title,merchant_id,city,currency,categories,redemption_start_at,redemption_end_at) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)")
            .bind(metadata.listing_id).bind(metadata.version).bind(&metadata.title).bind(metadata.merchant_id).bind(&metadata.city).bind(&metadata.currency).bind(categories).bind(timestamp(metadata.redemption_start_at.as_ref())?).bind(timestamp(metadata.redemption_end_at.as_ref())?).execute(&self.pool).await.map_err(|_| "offer metadata unavailable".to_owned())?;
        Ok(metadata)
    }
}
