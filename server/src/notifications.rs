use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Notification {
    pub id: Uuid,
    pub kind: String,
    pub title: String,
    pub body: String,
    pub data: Value,
    pub read_at: Option<String>,
    pub saved: bool,
    pub created_at: String,
}

#[derive(Debug, Clone)]
pub struct NotificationDraft {
    pub recipient: NotificationRecipient,
    pub kind: String,
    pub title: String,
    pub body: String,
    pub data: Value,
    pub trade_id: Option<Uuid>,
    pub dedupe_key: Option<String>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificationRecipient {
    Account(Uuid),
    Guest(Uuid),
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct NotificationPage {
    pub items: Vec<Notification>,
    pub next_cursor: Option<Uuid>,
    pub unread_count: u64,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct NotificationSync {
    pub saved: Vec<Notification>,
    pub rejected_ids: Vec<Uuid>,
}

#[derive(Debug, thiserror::Error)]
pub enum NotificationError {
    #[error("invalid notification request: {0}")]
    Invalid(&'static str),
    #[error("notification not found")]
    NotFound,
    #[error("notifications unavailable")]
    Unavailable,
}
pub type NotificationResult<T> = Result<T, NotificationError>;

#[async_trait]
pub trait NotificationStore: Send + Sync {
    async fn create(&self, draft: NotificationDraft) -> NotificationResult<Notification>;
    async fn list(
        &self,
        recipient: NotificationRecipient,
        after: Option<Uuid>,
        limit: u16,
    ) -> NotificationResult<NotificationPage>;
    async fn mark_read(
        &self,
        recipient: NotificationRecipient,
        id: Uuid,
    ) -> NotificationResult<Notification>;
    async fn mark_all_read(&self, recipient: NotificationRecipient) -> NotificationResult<u64>;
    async fn sync_saved(
        &self,
        recipient: NotificationRecipient,
        ids: Vec<Uuid>,
    ) -> NotificationResult<NotificationSync>;
    async fn unsave(
        &self,
        recipient: NotificationRecipient,
        id: Uuid,
    ) -> NotificationResult<Notification>;
}

pub struct NotificationService {
    store: Arc<dyn NotificationStore>,
}
impl NotificationService {
    pub fn new(store: Arc<dyn NotificationStore>) -> Self {
        Self { store }
    }
    pub async fn publish(&self, draft: NotificationDraft) -> NotificationResult<Notification> {
        if draft.kind.trim().is_empty() || draft.kind.chars().count() > 80 {
            return Err(NotificationError::Invalid(
                "notification kind must be 1 to 80 characters",
            ));
        }
        if draft.title.trim().is_empty() || draft.title.chars().count() > 160 {
            return Err(NotificationError::Invalid(
                "notification title must be 1 to 160 characters",
            ));
        }
        if draft.body.trim().is_empty() || draft.body.chars().count() > 2000 {
            return Err(NotificationError::Invalid(
                "notification body must be 1 to 2000 characters",
            ));
        }
        self.store.create(draft).await
    }
    pub async fn list(
        &self,
        recipient: NotificationRecipient,
        after: Option<Uuid>,
        limit: u16,
    ) -> NotificationResult<NotificationPage> {
        if !(1..=100).contains(&limit) {
            return Err(NotificationError::Invalid(
                "limit must be between 1 and 100",
            ));
        }
        self.store.list(recipient, after, limit).await
    }
    pub async fn mark_read(
        &self,
        recipient: NotificationRecipient,
        id: Uuid,
    ) -> NotificationResult<Notification> {
        self.store.mark_read(recipient, id).await
    }
    pub async fn mark_all_read(&self, recipient: NotificationRecipient) -> NotificationResult<u64> {
        self.store.mark_all_read(recipient).await
    }
    pub async fn sync_saved(
        &self,
        recipient: NotificationRecipient,
        ids: Vec<Uuid>,
    ) -> NotificationResult<NotificationSync> {
        if ids.len() > 100 {
            return Err(NotificationError::Invalid(
                "at most 100 notification IDs may be synchronized",
            ));
        }
        self.store.sync_saved(recipient, ids).await
    }
    pub async fn unsave(
        &self,
        recipient: NotificationRecipient,
        id: Uuid,
    ) -> NotificationResult<Notification> {
        self.store.unsave(recipient, id).await
    }
}
