use crate::notifications::*;
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

pub struct PostgresNotificationStore {
    pool: PgPool,
}
impl PostgresNotificationStore {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}
#[derive(FromRow)]
struct Row {
    id: Uuid,
    kind: String,
    title: String,
    body: String,
    data: serde_json::Value,
    read_at: Option<DateTime<Utc>>,
    saved_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
}
fn domain(row: Row) -> Notification {
    Notification {
        id: row.id,
        kind: row.kind,
        title: row.title,
        body: row.body,
        data: row.data,
        read_at: row.read_at.map(|v| v.to_rfc3339()),
        saved: row.saved_at.is_some(),
        created_at: row.created_at.to_rfc3339(),
    }
}
const COLUMNS: &str = "id,kind,title,body,data,read_at,saved_at,created_at";

#[async_trait]
impl NotificationStore for PostgresNotificationStore {
    async fn create(&self, draft: NotificationDraft) -> NotificationResult<Notification> {
        let id = Uuid::new_v4();
        let dedupe_key = draft.dedupe_key.clone();
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|_| NotificationError::Unavailable)?;
        let (user_id, guest_session_id) = match draft.recipient {
            NotificationRecipient::Account(id) => (Some(id), None),
            NotificationRecipient::Guest(id) => {
                let linked_user_id: Option<Uuid> = sqlx::query_scalar(
                    "SELECT linked_user_id FROM guest_sessions WHERE id=$1 FOR UPDATE",
                )
                .bind(id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(|_| NotificationError::Unavailable)?
                .flatten();
                match linked_user_id {
                    Some(user_id) => (Some(user_id), None),
                    None => (None, Some(id)),
                }
            }
        };
        let inserted_id = sqlx::query_scalar::<_, Uuid>("INSERT INTO notifications (id,user_id,guest_session_id,trade_id,dedupe_key,kind,title,body,data) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9) ON CONFLICT (dedupe_key) WHERE dedupe_key IS NOT NULL DO NOTHING RETURNING id")
            .bind(id).bind(user_id).bind(guest_session_id).bind(draft.trade_id).bind(draft.dedupe_key).bind(draft.kind).bind(draft.title).bind(draft.body).bind(draft.data)
            .fetch_optional(&mut *tx).await.map_err(|_| NotificationError::Unavailable)?;
        let notification_id = match inserted_id {
            Some(id) => id,
            None => {
                sqlx::query_scalar::<_, Uuid>("SELECT id FROM notifications WHERE dedupe_key=$1")
                    .bind(dedupe_key)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(|_| NotificationError::Unavailable)?
                    .ok_or(NotificationError::Unavailable)?
            }
        };
        let row =
            sqlx::query_as::<_, Row>(&format!("SELECT {COLUMNS} FROM notifications WHERE id=$1"))
                .bind(notification_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(|_| NotificationError::Unavailable)?;
        tx.commit()
            .await
            .map_err(|_| NotificationError::Unavailable)?;
        Ok(domain(row))
    }
    async fn list(
        &self,
        recipient: NotificationRecipient,
        after: Option<Uuid>,
        limit: u16,
    ) -> NotificationResult<NotificationPage> {
        let (column, recipient_id) = match recipient {
            NotificationRecipient::Account(id) => ("user_id", id),
            NotificationRecipient::Guest(id) => ("guest_session_id", id),
        };
        let guest_filter = if matches!(recipient, NotificationRecipient::Guest(_)) {
            " AND kind IN ('payment_required','payment_received','checkout_completed','checkout_cancelled','checkout_unresolved')"
        } else {
            ""
        };
        let cursor = if let Some(after_id) = after {
            sqlx::query_scalar::<_, DateTime<Utc>>(&format!(
                "SELECT created_at FROM notifications WHERE id=$1 AND {column}=$2{guest_filter}"
            ))
            .bind(after_id)
            .bind(recipient_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|_| NotificationError::Unavailable)?
            .map(|created_at| (created_at, after_id))
        } else {
            None
        };
        let cursor_is_valid = after.is_none() || cursor.is_some();
        let cursor_created_at = cursor.as_ref().map(|(created_at, _)| *created_at);
        let cursor_id = cursor.map(|(_, id)| id);
        let query = format!(
            "SELECT {COLUMNS} FROM notifications WHERE {column}=$1 AND $2::boolean AND ($3::timestamptz IS NULL OR (created_at,id)<($3,$4)){guest_filter} ORDER BY created_at DESC,id DESC LIMIT $5"
        );
        let mut rows = sqlx::query_as::<_, Row>(&query)
            .bind(recipient_id)
            .bind(cursor_is_valid)
            .bind(cursor_created_at)
            .bind(cursor_id)
            .bind(i64::from(limit) + 1)
            .fetch_all(&self.pool)
            .await
            .map_err(|_| NotificationError::Unavailable)?;
        let more = rows.len() > usize::from(limit);
        if more {
            rows.truncate(usize::from(limit));
        }
        let next_cursor = if more {
            rows.last().map(|v| v.id)
        } else {
            None
        };
        let count_query = format!(
            "SELECT count(*) FROM notifications WHERE {column}=$1 AND read_at IS NULL{guest_filter}"
        );
        let unread_count: i64 = sqlx::query_scalar(&count_query)
            .bind(recipient_id)
            .fetch_one(&self.pool)
            .await
            .map_err(|_| NotificationError::Unavailable)?;
        Ok(NotificationPage {
            items: rows.into_iter().map(domain).collect(),
            next_cursor,
            unread_count: unread_count.try_into().unwrap_or(0),
        })
    }
    async fn mark_read(
        &self,
        recipient: NotificationRecipient,
        id: Uuid,
    ) -> NotificationResult<Notification> {
        let (column, recipient_id) = match recipient {
            NotificationRecipient::Account(id) => ("user_id", id),
            NotificationRecipient::Guest(id) => ("guest_session_id", id),
        };
        sqlx::query(&format!("UPDATE notifications SET read_at=COALESCE(read_at,clock_timestamp()) WHERE id=$1 AND {column}=$2")).bind(id).bind(recipient_id).execute(&self.pool).await.map_err(|_| NotificationError::Unavailable)?;
        sqlx::query_as::<_, Row>(&format!(
            "SELECT {COLUMNS} FROM notifications WHERE id=$1 AND {column}=$2"
        ))
        .bind(id)
        .bind(recipient_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|_| NotificationError::Unavailable)?
        .map(domain)
        .ok_or(NotificationError::NotFound)
    }
    async fn mark_all_read(&self, recipient: NotificationRecipient) -> NotificationResult<u64> {
        let (column, recipient_id) = match recipient {
            NotificationRecipient::Account(id) => ("user_id", id),
            NotificationRecipient::Guest(id) => ("guest_session_id", id),
        };
        let guest_filter = if matches!(recipient, NotificationRecipient::Guest(_)) {
            " AND kind IN ('payment_required','payment_received','checkout_completed','checkout_cancelled','checkout_unresolved')"
        } else {
            ""
        };
        let result = sqlx::query(&format!("UPDATE notifications SET read_at=clock_timestamp() WHERE {column}=$1 AND read_at IS NULL{guest_filter}")).bind(recipient_id).execute(&self.pool).await.map_err(|_| NotificationError::Unavailable)?;
        Ok(result.rows_affected())
    }
    async fn sync_saved(
        &self,
        recipient: NotificationRecipient,
        ids: Vec<Uuid>,
    ) -> NotificationResult<NotificationSync> {
        let mut unique_ids = Vec::with_capacity(ids.len());
        for id in ids {
            if !unique_ids.contains(&id) {
                unique_ids.push(id);
            }
        }
        let (column, recipient_id) = match recipient {
            NotificationRecipient::Account(id) => ("user_id", id),
            NotificationRecipient::Guest(id) => ("guest_session_id", id),
        };
        let guest_filter = if matches!(recipient, NotificationRecipient::Guest(_)) {
            " AND kind IN ('payment_required','payment_received','checkout_completed','checkout_cancelled','checkout_unresolved')"
        } else {
            ""
        };
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|_| NotificationError::Unavailable)?;
        let mut accepted = Vec::new();
        let mut lock_ids = unique_ids.clone();
        lock_ids.sort_unstable();
        for id in &lock_ids {
            let result = sqlx::query(&format!(
                "UPDATE notifications SET saved_at=COALESCE(saved_at,clock_timestamp()) WHERE id=$1 AND {column}=$2{guest_filter}"
            ))
            .bind(id)
            .bind(recipient_id)
            .execute(&mut *tx)
            .await
            .map_err(|_| NotificationError::Unavailable)?;
            if result.rows_affected() == 1 {
                accepted.push(*id);
            }
        }
        let rows = if accepted.is_empty() {
            Vec::new()
        } else {
            sqlx::query_as::<_, Row>(&format!(
                "SELECT {COLUMNS} FROM notifications WHERE {column}=$1 AND id = ANY($2){guest_filter} ORDER BY created_at DESC,id DESC"
            ))
            .bind(recipient_id)
            .bind(&accepted)
            .fetch_all(&mut *tx)
            .await
            .map_err(|_| NotificationError::Unavailable)?
        };
        tx.commit()
            .await
            .map_err(|_| NotificationError::Unavailable)?;
        let accepted_ids: std::collections::HashSet<_> = accepted.into_iter().collect();
        Ok(NotificationSync {
            saved: rows.into_iter().map(domain).collect(),
            rejected_ids: unique_ids
                .into_iter()
                .filter(|id| !accepted_ids.contains(id))
                .collect(),
        })
    }
    async fn unsave(
        &self,
        recipient: NotificationRecipient,
        id: Uuid,
    ) -> NotificationResult<Notification> {
        let (column, recipient_id) = match recipient {
            NotificationRecipient::Account(id) => ("user_id", id),
            NotificationRecipient::Guest(id) => ("guest_session_id", id),
        };
        sqlx::query(&format!(
            "UPDATE notifications SET saved_at=NULL WHERE id=$1 AND {column}=$2"
        ))
        .bind(id)
        .bind(recipient_id)
        .execute(&self.pool)
        .await
        .map_err(|_| NotificationError::Unavailable)?;
        sqlx::query_as::<_, Row>(&format!(
            "SELECT {COLUMNS} FROM notifications WHERE id=$1 AND {column}=$2"
        ))
        .bind(id)
        .bind(recipient_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|_| NotificationError::Unavailable)?
        .map(domain)
        .ok_or(NotificationError::NotFound)
    }
}
