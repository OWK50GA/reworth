use crate::guest::{
    GuestCleanupReport, GuestError, GuestLinkSummary, GuestResult, GuestSession, GuestSessionStore,
};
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
    last_meaningful_activity_at: DateTime<Utc>,
    activity_count: i64,
    activity_score: i32,
    consistency_score: i32,
    active_transaction_count: i32,
    linked_user_id: Option<Uuid>,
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
        let now = Utc::now();
        Ok(GuestSession {
            id,
            expires_at,
            last_meaningful_activity_at: now,
            activity_count: 0,
            activity_score: 0,
            consistency_score: 0,
            active_transaction_count: 0,
            linked_user_id: None,
        })
    }
    async fn resolve(&self, token_hash: &str) -> GuestResult<Option<GuestSession>> {
        sqlx::query("UPDATE guest_sessions SET last_seen_at=clock_timestamp() WHERE token_hash=$1 AND revoked_at IS NULL AND expires_at>clock_timestamp()")
            .bind(token_hash).execute(&self.pool).await.map_err(|_| GuestError::Unavailable)?;
        sqlx::query_as::<_, Row>("SELECT id,expires_at,last_meaningful_activity_at,activity_count,activity_score,consistency_score,active_transaction_count,linked_user_id FROM guest_sessions WHERE token_hash=$1 AND revoked_at IS NULL AND expires_at>clock_timestamp()")
            .bind(token_hash).fetch_optional(&self.pool).await.map(|row| row.map(|row| GuestSession { id: row.id, expires_at: row.expires_at, last_meaningful_activity_at: row.last_meaningful_activity_at, activity_count: row.activity_count, activity_score: row.activity_score, consistency_score: row.consistency_score, active_transaction_count: row.active_transaction_count, linked_user_id: row.linked_user_id })).map_err(|_| GuestError::Unavailable)
    }
    async fn revoke(&self, id: Uuid) -> GuestResult<()> {
        let result = sqlx::query("UPDATE guest_sessions SET revoked_at=clock_timestamp() WHERE id=$1 AND revoked_at IS NULL AND active_transaction_count=0").bind(id).execute(&self.pool).await.map_err(|_| GuestError::Unavailable)?;
        if result.rows_affected() == 1 {
            return Ok(());
        }
        let active: Option<i32> = sqlx::query_scalar(
            "SELECT active_transaction_count FROM guest_sessions WHERE id=$1 AND revoked_at IS NULL",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|_| GuestError::Unavailable)?;
        if active.is_some_and(|count| count > 0) {
            Err(GuestError::ActiveTransaction)
        } else {
            Err(GuestError::Invalid)
        }
    }
    async fn record_activity(&self, id: Uuid, weight: i32) -> GuestResult<()> {
        let result = sqlx::query(
            "WITH next AS MATERIALIZED (
                SELECT id,
                    LEAST(83, activity_score + $2) AS next_activity_score,
                    LEAST(30, consistency_score + CASE
                        WHEN last_meaningful_activity_at::date < clock_timestamp()::date
                        THEN 1 ELSE 0 END) AS next_consistency_score
                FROM guest_sessions
                WHERE id = $1
                  AND revoked_at IS NULL
                  AND (expires_at > clock_timestamp() OR active_transaction_count > 0)
            )
            UPDATE guest_sessions AS session
            SET last_meaningful_activity_at = clock_timestamp(),
                activity_count = session.activity_count + 1,
                activity_score = next.next_activity_score,
                consistency_score = next.next_consistency_score,
                expires_at = CASE
                    WHEN session.active_transaction_count > 0 THEN session.expires_at
                    ELSE GREATEST(
                        clock_timestamp() + interval '7 days',
                        LEAST(
                            clock_timestamp() + interval '90 days',
                            clock_timestamp() + interval '7 days'
                                + LEAST(
                                    next.next_activity_score + next.next_consistency_score,
                                    83
                                ) * interval '1 day'
                        )
                    )
                END
            FROM next
            WHERE session.id = next.id",
        )
        .bind(id)
        .bind(weight)
        .execute(&self.pool)
        .await
        .map_err(|_| GuestError::Unavailable)?;
        if result.rows_affected() == 0 {
            return Err(GuestError::Invalid);
        }
        Ok(())
    }
    async fn record_trade_activity(
        &self,
        id: Uuid,
        trade_id: Uuid,
        activity: crate::guest::GuestActivity,
    ) -> GuestResult<()> {
        let kind = match activity {
            crate::guest::GuestActivity::CheckoutStarted => "checkout_started",
            crate::guest::GuestActivity::TradePolled
            | crate::guest::GuestActivity::TradeCancelled => {
                return self.record_activity(id, activity.weight()).await;
            }
        };
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|_| GuestError::Unavailable)?;
        let inserted = sqlx::query(
            "INSERT INTO guest_activity_events (guest_session_id,trade_id,kind) VALUES ($1,$2,$3) ON CONFLICT DO NOTHING",
        )
        .bind(id)
        .bind(trade_id)
        .bind(kind)
        .execute(&mut *tx)
        .await
        .map_err(|_| GuestError::Unavailable)?;
        if inserted.rows_affected() == 0 {
            tx.commit().await.map_err(|_| GuestError::Unavailable)?;
            return Ok(());
        }
        let result = sqlx::query(
            "WITH next AS MATERIALIZED (
                SELECT id,
                    LEAST(83, activity_score + $2) AS next_activity_score,
                    LEAST(30, consistency_score + CASE
                        WHEN last_meaningful_activity_at::date < clock_timestamp()::date
                        THEN 1 ELSE 0 END) AS next_consistency_score
                FROM guest_sessions
                WHERE id = $1
                  AND revoked_at IS NULL
                  AND (expires_at > clock_timestamp() OR active_transaction_count > 0)
            )
            UPDATE guest_sessions AS session
            SET last_meaningful_activity_at = clock_timestamp(),
                activity_count = session.activity_count + 1,
                activity_score = next.next_activity_score,
                consistency_score = next.next_consistency_score,
                expires_at = CASE
                    WHEN session.active_transaction_count > 0 THEN session.expires_at
                    ELSE GREATEST(
                        clock_timestamp() + interval '7 days',
                        LEAST(
                            clock_timestamp() + interval '90 days',
                            clock_timestamp() + interval '7 days'
                                + LEAST(
                                    next.next_activity_score + next.next_consistency_score,
                                    83
                                ) * interval '1 day'
                        )
                    )
                END
            FROM next
            WHERE session.id = next.id",
        )
        .bind(id)
        .bind(activity.weight())
        .execute(&mut *tx)
        .await
        .map_err(|_| GuestError::Unavailable)?;
        if result.rows_affected() == 0 {
            return Err(GuestError::Invalid);
        }
        tx.commit().await.map_err(|_| GuestError::Unavailable)?;
        Ok(())
    }
    async fn pin_transaction(&self, id: Uuid) -> GuestResult<()> {
        let result = sqlx::query("UPDATE guest_sessions SET active_transaction_count=active_transaction_count+1,expires_at=GREATEST(expires_at,clock_timestamp()+interval '100 years') WHERE id=$1 AND revoked_at IS NULL AND (expires_at>clock_timestamp() OR active_transaction_count>0)").bind(id).execute(&self.pool).await.map_err(|_| GuestError::Unavailable)?;
        if result.rows_affected() == 0 {
            return Err(GuestError::Invalid);
        }
        Ok(())
    }
    async fn unpin_transaction(&self, id: Uuid) -> GuestResult<()> {
        let result = sqlx::query("UPDATE guest_sessions SET active_transaction_count=active_transaction_count-1,expires_at=CASE WHEN active_transaction_count>1 THEN expires_at ELSE GREATEST(clock_timestamp()+interval '30 days',last_meaningful_activity_at+interval '7 days',LEAST(last_meaningful_activity_at+interval '90 days',last_meaningful_activity_at+interval '7 days'+LEAST(activity_score+consistency_score,83)*interval '1 day')) END WHERE id=$1 AND revoked_at IS NULL AND active_transaction_count>0").bind(id).execute(&self.pool).await.map_err(|_| GuestError::Unavailable)?;
        if result.rows_affected() == 0 {
            return Err(GuestError::Invalid);
        }
        Ok(())
    }
    async fn link_to_account(
        &self,
        token_hash: &str,
        user_id: Uuid,
    ) -> GuestResult<GuestLinkSummary> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|_| GuestError::Unavailable)?;
        let row = sqlx::query_as::<_, (Uuid, Option<Uuid>)>(
            "SELECT id,linked_user_id FROM guest_sessions WHERE token_hash=$1 AND revoked_at IS NULL AND (expires_at>clock_timestamp() OR active_transaction_count>0) FOR UPDATE",
        )
        .bind(token_hash)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|_| GuestError::Unavailable)?
        .ok_or(GuestError::Invalid)?;
        if row.1.is_some_and(|linked| linked != user_id) {
            return Err(GuestError::Conflict);
        }
        sqlx::query(
            "DELETE FROM notifications WHERE guest_session_id=$1 AND kind NOT IN ('payment_required','payment_received','checkout_completed','checkout_cancelled','checkout_unresolved')",
        )
        .bind(row.0)
        .execute(&mut *tx)
        .await
        .map_err(|_| GuestError::Unavailable)?;
        let deleted_duplicates = sqlx::query(
            "DELETE FROM notifications guest USING notifications account WHERE guest.guest_session_id=$1 AND account.user_id=$2 AND guest.dedupe_key IS NOT NULL AND guest.dedupe_key=account.dedupe_key",
        )
        .bind(row.0)
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(|_| GuestError::Unavailable)?;
        let moved = sqlx::query(
            "UPDATE notifications SET user_id=$2,guest_session_id=NULL WHERE guest_session_id=$1",
        )
        .bind(row.0)
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(|_| GuestError::Unavailable)?;
        sqlx::query(
            "UPDATE guest_sessions SET linked_user_id=$2,linked_at=COALESCE(linked_at,clock_timestamp()) WHERE id=$1",
        )
        .bind(row.0)
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(|_| GuestError::Unavailable)?;
        tx.commit().await.map_err(|_| GuestError::Unavailable)?;
        Ok(GuestLinkSummary {
            session_id: row.0,
            migrated_notifications: moved.rows_affected() + deleted_duplicates.rows_affected(),
        })
    }
    async fn cleanup(&self) -> GuestResult<GuestCleanupReport> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|_| GuestError::Unavailable)?;
        let notifications = sqlx::query(
            "DELETE FROM notifications WHERE guest_session_id IN (SELECT id FROM guest_sessions WHERE active_transaction_count=0) AND kind IN ('payment_received','checkout_completed','checkout_cancelled','checkout_unresolved') AND created_at < clock_timestamp()-interval '30 days'",
        )
        .execute(&mut *tx)
        .await
        .map_err(|_| GuestError::Unavailable)?;
        let sessions = sqlx::query(
            "DELETE FROM guest_sessions WHERE active_transaction_count=0 AND linked_user_id IS NULL AND (revoked_at IS NOT NULL OR expires_at<=clock_timestamp())",
        )
        .execute(&mut *tx)
        .await
        .map_err(|_| GuestError::Unavailable)?;
        tx.commit().await.map_err(|_| GuestError::Unavailable)?;
        Ok(GuestCleanupReport {
            deleted_sessions: sessions.rows_affected(),
            deleted_notifications: notifications.rows_affected(),
        })
    }
}
