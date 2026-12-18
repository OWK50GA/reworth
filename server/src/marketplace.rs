//! Marketplace queries and commands over replaceable ports, independent of HTTP.
use crate::{
    domain::{EntitlementId, EntitlementStatus, TradeId},
    offer::{OfferMediaStore, OfferMetadata, OfferMetadataStore},
    ports::*,
    trade::*,
};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::Serialize;
use std::{collections::HashMap, sync::Arc};
use uuid::Uuid;

#[derive(Clone, Copy)]
pub struct PageRequest {
    pub after: Option<Uuid>,
    pub limit: u16,
}
impl PageRequest {
    pub fn new(after: Option<Uuid>, limit: u16) -> PortResult<Self> {
        if !(1..=100).contains(&limit) {
            return Err(PortError::Conflict);
        }
        Ok(Self { after, limit })
    }
}
pub struct Page<T> {
    pub items: Vec<T>,
    pub next_cursor: Option<Uuid>,
}
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct UnitPass {
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub unit: String,
    pub remaining: u64,
}
pub struct OwnedEntitlement {
    pub id: EntitlementId,
    pub status: EntitlementStatus,
    pub listing_id: Option<Uuid>,
    pub pass: UnitPass,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PublicListingStatus {
    Available,
    Reserved,
    Sold,
    Expired,
}
impl PublicListingStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Available => "available",
            Self::Reserved => "reserved",
            Self::Sold => "sold",
            Self::Expired => "expired",
        }
    }
}

pub struct PublicListing {
    pub listing: Listing,
    pub listed_at: DateTime<Utc>,
    pub status: PublicListingStatus,
    pub pass: UnitPass,
}

pub struct PublicOffer {
    pub listing: PublicListing,
    pub metadata: Option<OfferMetadata>,
}

pub struct MerchantOfferDraft {
    pub listing: Listing,
    pub unit: String,
    pub remaining_units: u64,
    pub metadata: OfferMetadata,
}

#[async_trait]
pub trait MerchantOfferStore: Send + Sync {
    async fn create(&self, draft: MerchantOfferDraft) -> PortResult<Listing>;
}

#[async_trait]
pub trait MarketplaceRead: Send + Sync {
    async fn entitlements(
        &self,
        owner: Uuid,
        page: PageRequest,
    ) -> PortResult<Page<OwnedEntitlement>>;
    /// Other owners' entitlements are indistinguishable from missing records.
    async fn entitlement(&self, id: EntitlementId, owner: Uuid) -> PortResult<OwnedEntitlement>;
    /// Only currently available, unexpired, correctly owned listings are public.
    async fn listings(&self, page: PageRequest) -> PortResult<Page<Listing>>;
    async fn listing(&self, id: Uuid) -> PortResult<Listing>;
    async fn unit_pass(&self, entitlement_id: EntitlementId) -> PortResult<UnitPass>;
    async fn public_listings(&self, page: PageRequest) -> PortResult<Page<PublicListing>>;
    async fn public_listing(&self, id: Uuid) -> PortResult<PublicListing>;
    async fn listing_snapshot(&self, id: Uuid) -> PortResult<PublicListing>;
}

pub struct MarketplaceService {
    reads: Arc<dyn MarketplaceRead>,
    trades: Arc<TradeService>,
    credentials: Option<Arc<dyn CredentialStore>>,
    metadata: Option<Arc<dyn OfferMetadataStore>>,
    media: Option<Arc<dyn OfferMediaStore>>,
    merchant_offers: Option<Arc<dyn MerchantOfferStore>>,
}
impl MarketplaceService {
    pub fn new(reads: Arc<dyn MarketplaceRead>, trades: Arc<TradeService>) -> Self {
        Self {
            reads,
            trades,
            credentials: None,
            metadata: None,
            media: None,
            merchant_offers: None,
        }
    }
    pub fn with_credentials(
        reads: Arc<dyn MarketplaceRead>,
        trades: Arc<TradeService>,
        credentials: Arc<dyn CredentialStore>,
    ) -> Self {
        Self {
            reads,
            trades,
            credentials: Some(credentials),
            metadata: None,
            media: None,
            merchant_offers: None,
        }
    }
    pub fn with_credentials_and_metadata(
        reads: Arc<dyn MarketplaceRead>,
        trades: Arc<TradeService>,
        credentials: Arc<dyn CredentialStore>,
        metadata: Arc<dyn OfferMetadataStore>,
    ) -> Self {
        Self {
            reads,
            trades,
            credentials: Some(credentials),
            metadata: Some(metadata),
            media: None,
            merchant_offers: None,
        }
    }
    pub fn with_media(mut self, media: Arc<dyn OfferMediaStore>) -> Self {
        self.media = Some(media);
        self
    }
    pub fn with_merchant_offer_store(mut self, store: Arc<dyn MerchantOfferStore>) -> Self {
        self.merchant_offers = Some(store);
        self
    }
    pub async fn entitlements(
        &self,
        owner: Uuid,
        page: PageRequest,
    ) -> PortResult<Page<OwnedEntitlement>> {
        self.reads
            .entitlements(owner, PageRequest::new(page.after, page.limit)?)
            .await
    }
    pub async fn entitlement(
        &self,
        id: EntitlementId,
        owner: Uuid,
    ) -> PortResult<OwnedEntitlement> {
        self.reads.entitlement(id, owner).await
    }
    pub async fn listings(&self, page: PageRequest) -> PortResult<Page<Listing>> {
        self.reads
            .listings(PageRequest::new(page.after, page.limit)?)
            .await
    }
    pub async fn listing(&self, id: Uuid) -> PortResult<Listing> {
        self.reads.listing(id).await
    }
    pub async fn unit_pass(&self, entitlement_id: EntitlementId) -> PortResult<UnitPass> {
        self.reads.unit_pass(entitlement_id).await
    }
    pub async fn public_listings(&self, page: PageRequest) -> PortResult<Page<PublicOffer>> {
        let page = self
            .reads
            .public_listings(PageRequest::new(page.after, page.limit)?)
            .await?;
        let ids: Vec<_> = page.items.iter().map(|item| item.listing.id).collect();
        let metadata = self.metadata_many(&ids).await?;
        Ok(Page {
            items: page
                .items
                .into_iter()
                .map(|listing| PublicOffer {
                    metadata: metadata.get(&listing.listing.id).cloned(),
                    listing,
                })
                .collect(),
            next_cursor: page.next_cursor,
        })
    }
    pub async fn public_listing(&self, id: Uuid) -> PortResult<PublicOffer> {
        let listing = self.reads.public_listing(id).await?;
        let metadata = self.metadata_many(&[id]).await?;
        Ok(PublicOffer {
            listing,
            metadata: metadata.get(&id).cloned(),
        })
    }
    pub async fn listing_snapshot(&self, id: Uuid) -> PortResult<PublicOffer> {
        let listing = self.reads.listing_snapshot(id).await?;
        let metadata = self.metadata_many(&[id]).await?;
        Ok(PublicOffer {
            listing,
            metadata: metadata.get(&id).cloned(),
        })
    }
    pub async fn offer_metadata(
        &self,
        listing_id: Uuid,
        version: Option<i32>,
    ) -> PortResult<Option<OfferMetadata>> {
        let Some(metadata) = &self.metadata else {
            return Ok(None);
        };
        let result = match version {
            Some(version) => metadata.version(listing_id, version).await,
            None => metadata.current(listing_id).await,
        };
        let Some(mut metadata) = result.map_err(|_| PortError::Unavailable)? else {
            return Ok(None);
        };
        self.attach_media(std::slice::from_mut(&mut metadata))
            .await?;
        Ok(Some(metadata))
    }

    async fn metadata_many(
        &self,
        listing_ids: &[Uuid],
    ) -> PortResult<HashMap<Uuid, OfferMetadata>> {
        let Some(metadata_store) = &self.metadata else {
            return Ok(HashMap::new());
        };
        let mut values = metadata_store
            .current_many(listing_ids)
            .await
            .map_err(|_| PortError::Unavailable)?;
        self.attach_media(&mut values).await?;
        Ok(values
            .into_iter()
            .map(|metadata| (metadata.listing_id, metadata))
            .collect())
    }

    async fn attach_media(&self, metadata: &mut [OfferMetadata]) -> PortResult<()> {
        let Some(media_store) = &self.media else {
            return Ok(());
        };
        let revisions: Vec<_> = metadata
            .iter()
            .map(|value| (value.listing_id, value.version))
            .collect();
        let records = media_store
            .list_many(&revisions)
            .await
            .map_err(|_| PortError::Unavailable)?;
        for record in records {
            if let Some(value) = metadata.iter_mut().find(|value| {
                value.listing_id == record.listing_id && value.version == record.metadata_version
            }) {
                value.media.push(record.media);
            }
        }
        Ok(())
    }
    pub async fn publish(&self, listing: Listing) -> PortResult<Listing> {
        self.trades.publish(listing).await
    }
    pub async fn create_merchant_offer(&self, draft: MerchantOfferDraft) -> PortResult<Listing> {
        self.merchant_offers
            .as_ref()
            .ok_or(PortError::Unavailable)?
            .create(draft)
            .await
    }
    pub async fn purchase(&self, purchase: Purchase) -> PortResult<PurchaseState> {
        self.trades.purchase(purchase).await
    }
    pub async fn purchase_for_principal(
        &self,
        purchase: Purchase,
        guest: bool,
    ) -> PortResult<PurchaseState> {
        self.trades.purchase_for_principal(purchase, guest).await
    }
    pub async fn trade(&self, id: TradeId, actor: Uuid) -> PortResult<PurchaseState> {
        self.trades.get(id, actor).await
    }
    pub async fn trade_for_principal(
        &self,
        id: TradeId,
        actor: Uuid,
        guest: bool,
    ) -> PortResult<PurchaseState> {
        self.trades.get_for_principal(id, actor, guest).await
    }
    pub async fn cancel(&self, id: TradeId, actor: Uuid) -> PortResult<PurchaseState> {
        self.trades.cancel(id, actor).await
    }
    pub async fn cancel_for_principal(
        &self,
        id: TradeId,
        actor: Uuid,
        guest: bool,
    ) -> PortResult<PurchaseState> {
        self.trades.cancel_for_principal(id, actor, guest).await
    }
    pub async fn redeem(&self, id: EntitlementId, owner: Uuid) -> PortResult<()> {
        self.credentials
            .as_ref()
            .ok_or(PortError::Unavailable)?
            .redeem_entitlement(id, owner)
            .await
    }
}
