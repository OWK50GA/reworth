//! Marketplace queries and commands over replaceable ports, independent of HTTP.
use crate::{
    domain::{EntitlementId, EntitlementStatus, TradeId},
    ports::*,
    trade::*,
};
use async_trait::async_trait;
use std::sync::Arc;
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
pub struct OwnedEntitlement {
    pub id: EntitlementId,
    pub status: EntitlementStatus,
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
}

pub struct MarketplaceService {
    reads: Arc<dyn MarketplaceRead>,
    trades: Arc<TradeService>,
    credentials: Option<Arc<dyn CredentialStore>>,
}
impl MarketplaceService {
    pub fn new(reads: Arc<dyn MarketplaceRead>, trades: Arc<TradeService>) -> Self {
        Self {
            reads,
            trades,
            credentials: None,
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
        }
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
    pub async fn publish(&self, listing: Listing) -> PortResult<Listing> {
        self.trades.publish(listing).await
    }
    pub async fn purchase(&self, purchase: Purchase) -> PortResult<PurchaseState> {
        self.trades.purchase(purchase).await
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
