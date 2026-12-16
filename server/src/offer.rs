use crate::{matching::OfferFacts, trade::Listing};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct OfferMerchant {
    pub id: Option<Uuid>,
    pub name: String,
    pub location: Option<String>,
    /// This is server-controlled display state. An unregistered seller must
    /// not be able to set it to true through a future write endpoint.
    pub verified: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct OfferMedia {
    pub id: Uuid,
    pub media_type: String,
    pub url: String,
    pub alt_text: Option<String>,
    pub position: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct OfferMetadata {
    pub listing_id: Uuid,
    pub version: i32,
    pub title: Option<String>,
    pub description: Option<String>,
    pub merchant_id: Option<Uuid>,
    pub merchant: Option<OfferMerchant>,
    pub city: Option<String>,
    pub currency: Option<String>,
    pub categories: Vec<String>,
    pub redemption: Option<String>,
    pub restrictions: Option<String>,
    pub redemption_start_at: Option<String>,
    pub redemption_end_at: Option<String>,
    #[serde(default)]
    pub media: Vec<OfferMedia>,
}

impl OfferMetadata {
    pub fn facts(&self, listing: &Listing, available: bool) -> OfferFacts {
        OfferFacts {
            listing_id: listing.id,
            seller_id: listing.seller_id,
            city: self.city.clone(),
            currency: self.currency.clone(),
            categories: self.categories.clone(),
            merchant_id: self.merchant_id,
            amount_shannons: listing.amount_shannons.get(),
            available,
            expires_at: listing.expires_at,
            redemption_start_at: self.redemption_start_at.as_deref().and_then(parse_time),
            redemption_end_at: self.redemption_end_at.as_deref().and_then(parse_time),
        }
    }
}

#[async_trait]
pub trait OfferMetadataStore: Send + Sync {
    async fn current(&self, listing_id: Uuid) -> Result<Option<OfferMetadata>, String>;
    async fn version(
        &self,
        listing_id: Uuid,
        version: i32,
    ) -> Result<Option<OfferMetadata>, String>;
    async fn append(&self, metadata: OfferMetadata) -> Result<OfferMetadata, String>;
}

#[async_trait]
pub trait OfferMediaStore: Send + Sync {
    async fn list(&self, listing_id: Uuid, version: i32) -> Result<Vec<OfferMedia>, String>;
}

fn parse_time(value: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(value)
        .ok()
        .map(|v| v.with_timezone(&Utc))
}
