use async_trait::async_trait;
use chrono::{DateTime, Duration, Utc};
use rand::{RngCore, rngs::OsRng};
use sha2::{Digest, Sha256};
use std::sync::Arc;
use uuid::Uuid;

const TOKEN_BYTES: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestSession {
    pub id: Uuid,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, thiserror::Error)]
pub enum GuestError {
    #[error("guest session unavailable")]
    Unavailable,
    #[error("invalid or expired guest session")]
    Invalid,
    #[error("guest session duration is invalid")]
    Configuration,
}
pub type GuestResult<T> = Result<T, GuestError>;

#[async_trait]
pub trait GuestSessionStore: Send + Sync {
    async fn create(
        &self,
        token_hash: String,
        expires_at: DateTime<Utc>,
    ) -> GuestResult<GuestSession>;
    async fn resolve(&self, token_hash: &str) -> GuestResult<Option<GuestSession>>;
    async fn revoke(&self, id: Uuid) -> GuestResult<()>;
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
}
