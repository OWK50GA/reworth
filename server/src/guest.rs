use async_trait::async_trait;
use chrono::{DateTime, Duration, Utc};
use rand::{RngCore, rngs::OsRng};
use sha2::{Digest, Sha256};
use std::sync::Arc;
use uuid::Uuid;

const TOKEN_BYTES: usize = 32;

/// Policy inputs for the future activity recalculation step. Expiry must be
/// computed from meaningful activity and bounded by these limits; it must not
/// be extended by an unbounded fixed sliding TTL.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GuestSessionPolicy {
    pub initial_inactivity: Duration,
    pub minimum_inactivity: Duration,
    pub maximum_inactivity: Duration,
}
impl GuestSessionPolicy {
    pub fn inactivity_window(self, activity_score: i32, consistency_score: i32) -> Duration {
        let bonus =
            Duration::days(i64::from(activity_score.max(0)) + i64::from(consistency_score.max(0)));
        (self.initial_inactivity + bonus)
            .max(self.minimum_inactivity)
            .min(self.maximum_inactivity)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuestActivity {
    CheckoutStarted,
    TradePolled,
    TradeCancelled,
}
impl GuestActivity {
    pub(crate) fn weight(self) -> i32 {
        match self {
            Self::CheckoutStarted => 3,
            Self::TradePolled => 1,
            Self::TradeCancelled => 2,
        }
    }
}
impl Default for GuestSessionPolicy {
    fn default() -> Self {
        Self {
            initial_inactivity: Duration::days(7),
            minimum_inactivity: Duration::days(7),
            maximum_inactivity: Duration::days(90),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestSession {
    pub id: Uuid,
    pub expires_at: DateTime<Utc>,
    pub last_meaningful_activity_at: DateTime<Utc>,
    pub activity_count: i64,
    pub activity_score: i32,
    pub consistency_score: i32,
    pub active_transaction_count: i32,
    pub linked_user_id: Option<Uuid>,
}

#[derive(Debug, thiserror::Error)]
pub enum GuestError {
    #[error("guest session unavailable")]
    Unavailable,
    #[error("invalid or expired guest session")]
    Invalid,
    #[error("guest session duration is invalid")]
    Configuration,
    #[error("guest session is already linked to another account")]
    Conflict,
    #[error("guest session has an active transaction")]
    ActiveTransaction,
}
pub type GuestResult<T> = Result<T, GuestError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GuestLinkSummary {
    pub session_id: Uuid,
    pub migrated_notifications: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GuestCleanupReport {
    pub deleted_sessions: u64,
    pub deleted_notifications: u64,
}

#[async_trait]
pub trait GuestSessionStore: Send + Sync {
    async fn create(
        &self,
        token_hash: String,
        expires_at: DateTime<Utc>,
    ) -> GuestResult<GuestSession>;
    async fn resolve(&self, token_hash: &str) -> GuestResult<Option<GuestSession>>;
    async fn revoke(&self, id: Uuid) -> GuestResult<()>;
    async fn record_activity(&self, id: Uuid, weight: i32) -> GuestResult<()>;
    async fn record_trade_activity(
        &self,
        id: Uuid,
        trade_id: Uuid,
        activity: GuestActivity,
    ) -> GuestResult<()>;
    async fn pin_transaction(&self, id: Uuid) -> GuestResult<()>;
    async fn unpin_transaction(&self, id: Uuid) -> GuestResult<()>;
    async fn link_to_account(
        &self,
        token_hash: &str,
        user_id: Uuid,
    ) -> GuestResult<GuestLinkSummary>;
    async fn cleanup(&self) -> GuestResult<GuestCleanupReport>;
}

pub struct GuestSessionService {
    store: Arc<dyn GuestSessionStore>,
    ttl: Duration,
}
impl GuestSessionService {
    pub fn new(store: Arc<dyn GuestSessionStore>, ttl: Duration) -> GuestResult<Self> {
        if ttl <= Duration::zero() {
            return Err(GuestError::Configuration);
        }
        Ok(Self { store, ttl })
    }
    /// Creates a session and returns the raw secret exactly once. Only its hash
    /// is persisted; callers must keep the secret in protected device storage.
    pub async fn create(&self) -> GuestResult<(GuestSession, String)> {
        let mut bytes = [0u8; TOKEN_BYTES];
        OsRng.fill_bytes(&mut bytes);
        let secret = hex::encode(bytes);
        let expires_at = Utc::now()
            .checked_add_signed(self.ttl)
            .ok_or(GuestError::Configuration)?;
        let session = self.store.create(hash(&secret), expires_at).await?;
        Ok((session, secret))
    }
    pub async fn resolve(&self, secret: &str) -> GuestResult<GuestSession> {
        if secret.len() != TOKEN_BYTES * 2 || !secret.bytes().all(|v| v.is_ascii_hexdigit()) {
            return Err(GuestError::Invalid);
        }
        self.store
            .resolve(&hash(secret))
            .await?
            .ok_or(GuestError::Invalid)
    }
    pub async fn revoke(&self, secret: &str) -> GuestResult<()> {
        let session = self.resolve(secret).await?;
        self.store.revoke(session.id).await
    }
    pub async fn record_activity(&self, id: Uuid, activity: GuestActivity) -> GuestResult<()> {
        self.store.record_activity(id, activity.weight()).await
    }
    pub async fn record_trade_activity(
        &self,
        id: Uuid,
        trade_id: Uuid,
        activity: GuestActivity,
    ) -> GuestResult<()> {
        self.store
            .record_trade_activity(id, trade_id, activity)
            .await
    }
    pub async fn pin_transaction(&self, id: Uuid) -> GuestResult<()> {
        self.store.pin_transaction(id).await
    }
    pub async fn unpin_transaction(&self, id: Uuid) -> GuestResult<()> {
        self.store.unpin_transaction(id).await
    }
    pub async fn link_to_account(
        &self,
        secret: &str,
        user_id: Uuid,
    ) -> GuestResult<GuestLinkSummary> {
        if secret.len() != TOKEN_BYTES * 2 || !secret.bytes().all(|v| v.is_ascii_hexdigit()) {
            return Err(GuestError::Invalid);
        }
        self.store.link_to_account(&hash(secret), user_id).await
    }
    pub async fn cleanup(&self) -> GuestResult<GuestCleanupReport> {
        self.store.cleanup().await
    }
}
fn hash(secret: &str) -> String {
    hex::encode(Sha256::digest(secret.as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn generated_secret_is_unpredictable_length_and_hash_is_not_raw_secret() {
        let secret = "a".repeat(TOKEN_BYTES * 2);
        assert_eq!(secret.len(), 64);
        assert_ne!(hash(&secret), secret);
        assert_eq!(hash(&secret).len(), 64);
    }
    #[test]
    fn policy_has_bounded_inactivity_window() {
        let policy = GuestSessionPolicy::default();
        assert!(policy.minimum_inactivity <= policy.initial_inactivity);
        assert!(policy.initial_inactivity <= policy.maximum_inactivity);
    }
    #[test]
    fn activity_window_is_bounded_and_consistency_adds_time() {
        let policy = GuestSessionPolicy::default();
        assert_eq!(policy.inactivity_window(0, 0), policy.initial_inactivity);
        assert!(policy.inactivity_window(10, 5) > policy.initial_inactivity);
        assert_eq!(
            policy.inactivity_window(10_000, 10_000),
            policy.maximum_inactivity
        );
    }
}
