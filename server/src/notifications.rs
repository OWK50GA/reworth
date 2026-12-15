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
    pub created_at: String,
}

#[derive(Debug, Clone)]
pub struct NotificationDraft {
    pub user_id: Uuid,
    pub kind: String,
    pub title: String,
    pub body: String,
    pub data: Value,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct NotificationPage {
    pub items: Vec<Notification>,
    pub next_cursor: Option<Uuid>,
    pub unread_count: u64,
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
        user_id: Uuid,
        after: Option<Uuid>,
        limit: u16,
    ) -> NotificationResult<NotificationPage>;
    async fn mark_read(&self, user_id: Uuid, id: Uuid) -> NotificationResult<Notification>;
    async fn mark_all_read(&self, user_id: Uuid) -> NotificationResult<u64>;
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
        user_id: Uuid,
        after: Option<Uuid>,
        limit: u16,
    ) -> NotificationResult<NotificationPage> {
        if !(1..=100).contains(&limit) {
            return Err(NotificationError::Invalid(
                "limit must be between 1 and 100",
            ));
        }
        self.store.list(user_id, after, limit).await
    }
    pub async fn mark_read(&self, user_id: Uuid, id: Uuid) -> NotificationResult<Notification> {
        self.store.mark_read(user_id, id).await
    }
    pub async fn mark_all_read(&self, user_id: Uuid) -> NotificationResult<u64> {
        self.store.mark_all_read(user_id).await
    }
}
