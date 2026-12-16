use crate::offer::{OfferMetadata, OfferMetadataStore};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};
use std::collections::HashSet;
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
    description: Option<String>,
    merchant_id: Option<Uuid>,
    merchant: Option<serde_json::Value>,
    city: Option<String>,
    currency: Option<String>,
    categories: serde_json::Value,
    redemption_instructions: Option<String>,
    restrictions: Option<String>,
    redemption_start_at: Option<DateTime<Utc>>,
    redemption_end_at: Option<DateTime<Utc>>,
}

fn domain(row: Row) -> Result<OfferMetadata, String> {
    Ok(OfferMetadata {
        listing_id: row.listing_id,
        version: row.version,
        title: row.title,
        description: row.description,
        merchant_id: row.merchant_id,
        merchant: row
            .merchant
            .map(serde_json::from_value)
            .transpose()
            .map_err(|_| "invalid metadata merchant".to_owned())?,
        city: row.city,
        currency: row.currency,
        categories: serde_json::from_value(row.categories)
            .map_err(|_| "invalid metadata categories".to_owned())?,
        redemption: row.redemption_instructions,
        restrictions: row.restrictions,
        redemption_start_at: row.redemption_start_at.map(|v| v.to_rfc3339()),
        redemption_end_at: row.redemption_end_at.map(|v| v.to_rfc3339()),
        media: Vec::new(),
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
        sqlx::query_as::<_, Row>("SELECT DISTINCT ON (listing_id) listing_id,version,title,description,merchant_id,merchant,city,currency,categories,redemption_instructions,restrictions,redemption_start_at,redemption_end_at FROM offer_metadata_versions WHERE listing_id=$1 ORDER BY listing_id,version DESC")
            .bind(listing_id).fetch_optional(&self.pool).await.map_err(|_| "offer metadata unavailable".to_owned())?.map(domain).transpose()
    }
    async fn current_many(&self, listing_ids: &[Uuid]) -> Result<Vec<OfferMetadata>, String> {
        if listing_ids.is_empty() {
            return Ok(Vec::new());
        }
        let rows = sqlx::query_as::<_, Row>("SELECT listing_id,version,title,description,merchant_id,merchant,city,currency,categories,redemption_instructions,restrictions,redemption_start_at,redemption_end_at FROM offer_metadata_versions WHERE listing_id = ANY($1) ORDER BY listing_id,version DESC")
            .bind(listing_ids)
            .fetch_all(&self.pool)
            .await
            .map_err(|_| "offer metadata unavailable".to_owned())?;
        let mut seen = HashSet::new();
        rows.into_iter()
            .filter_map(|row| seen.insert(row.listing_id).then_some(row))
            .map(domain)
            .collect()
    }
    async fn version(
        &self,
        listing_id: Uuid,
        version: i32,
    ) -> Result<Option<OfferMetadata>, String> {
        sqlx::query_as::<_, Row>("SELECT listing_id,version,title,description,merchant_id,merchant,city,currency,categories,redemption_instructions,restrictions,redemption_start_at,redemption_end_at FROM offer_metadata_versions WHERE listing_id=$1 AND version=$2")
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
        let merchant = metadata
            .merchant
            .as_ref()
            .map(serde_json::to_value)
            .transpose()
            .map_err(|_| "invalid metadata merchant".to_owned())?;
        sqlx::query("INSERT INTO offer_metadata_versions (listing_id,version,title,description,merchant_id,merchant,city,currency,categories,redemption_instructions,restrictions,redemption_start_at,redemption_end_at) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13)")
            .bind(metadata.listing_id).bind(metadata.version).bind(&metadata.title).bind(&metadata.description).bind(metadata.merchant_id).bind(merchant).bind(&metadata.city).bind(&metadata.currency).bind(categories).bind(&metadata.redemption).bind(&metadata.restrictions).bind(timestamp(metadata.redemption_start_at.as_ref())?).bind(timestamp(metadata.redemption_end_at.as_ref())?).execute(&self.pool).await.map_err(|_| "offer metadata unavailable".to_owned())?;
        Ok(metadata)
    }
}
