use crate::guest::{GuestError, GuestResult, GuestSession, GuestSessionStore};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

pub struct PostgresGuestSessionStore {
    pool: PgPool,
}
impl PostgresGuestSessionStore {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}
#[derive(FromRow)]
struct Row {
    id: Uuid,
    expires_at: DateTime<Utc>,
}

#[async_trait]
impl GuestSessionStore for PostgresGuestSessionStore {
    async fn create(
        &self,
        token_hash: String,
        expires_at: DateTime<Utc>,
    ) -> GuestResult<GuestSession> {
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO guest_sessions (id,token_hash,expires_at) VALUES ($1,$2,$3)")
            .bind(id)
            .bind(token_hash)
            .bind(expires_at)
            .execute(&self.pool)
            .await
            .map_err(|_| GuestError::Unavailable)?;
        Ok(GuestSession { id, expires_at })
    }
    async fn resolve(&self, token_hash: &str) -> GuestResult<Option<GuestSession>> {
        sqlx::query("UPDATE guest_sessions SET last_seen_at=clock_timestamp() WHERE token_hash=$1 AND revoked_at IS NULL AND expires_at>clock_timestamp()")
            .bind(token_hash).execute(&self.pool).await.map_err(|_| GuestError::Unavailable)?;
        sqlx::query_as::<_, Row>("SELECT id,expires_at FROM guest_sessions WHERE token_hash=$1 AND revoked_at IS NULL AND expires_at>clock_timestamp()")
            .bind(token_hash).fetch_optional(&self.pool).await.map(|row| row.map(|row| GuestSession { id: row.id, expires_at: row.expires_at })).map_err(|_| GuestError::Unavailable)
    }
    async fn revoke(&self, id: Uuid) -> GuestResult<()> {
        sqlx::query("UPDATE guest_sessions SET revoked_at=clock_timestamp() WHERE id=$1 AND revoked_at IS NULL").bind(id).execute(&self.pool).await.map_err(|_| GuestError::Unavailable)?;
        Ok(())
    }
}
