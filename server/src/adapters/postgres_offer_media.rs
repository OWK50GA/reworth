use crate::{
    offer::{OfferMedia, OfferMediaStore},
    storage::MediaUrlStore,
};
use async_trait::async_trait;
use sqlx::{FromRow, PgPool};
use std::sync::Arc;
use uuid::Uuid;

pub struct PostgresOfferMediaStore {
    pool: PgPool,
    urls: Arc<dyn MediaUrlStore>,
}

impl PostgresOfferMediaStore {
    pub fn new(pool: PgPool, urls: Arc<dyn MediaUrlStore>) -> Self {
        Self { pool, urls }
    }
}

#[derive(FromRow)]
struct Row {
    id: Uuid,
    object_key: String,
    media_type: String,
    alt_text: Option<String>,
    position: i32,
}

#[async_trait]
impl OfferMediaStore for PostgresOfferMediaStore {
    async fn list(&self, listing_id: Uuid, version: i32) -> Result<Vec<OfferMedia>, String> {
        let rows = sqlx::query_as::<_, Row>(
            "SELECT id,object_key,media_type,alt_text,position FROM offer_media WHERE listing_id=$1 AND metadata_version=$2 ORDER BY position,id",
        )
        .bind(listing_id)
        .bind(version)
        .fetch_all(&self.pool)
        .await
        .map_err(|_| "offer media unavailable".to_owned())?;
        rows.into_iter()
            .map(|row| {
                let url = self
                    .urls
                    .url_for(&row.object_key)
                    .map_err(|_| "offer media URL unavailable".to_owned())?;
                Ok(OfferMedia {
                    id: row.id,
                    media_type: row.media_type,
                    url,
                    alt_text: row.alt_text,
                    position: row.position,
                })
            })
            .collect()
    }
}
