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
        created_at: row.created_at.to_rfc3339(),
    }
}
const COLUMNS: &str = "id,kind,title,body,data,read_at,created_at";

#[async_trait]
impl NotificationStore for PostgresNotificationStore {
    async fn create(&self, draft: NotificationDraft) -> NotificationResult<Notification> {
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO notifications (id,user_id,kind,title,body,data) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(id).bind(draft.user_id).bind(draft.kind).bind(draft.title).bind(draft.body).bind(draft.data)
            .execute(&self.pool).await.map_err(|_| NotificationError::Unavailable)?;
        sqlx::query_as::<_, Row>(&format!("SELECT {COLUMNS} FROM notifications WHERE id=$1"))
            .bind(id)
            .fetch_one(&self.pool)
            .await
            .map(domain)
            .map_err(|_| NotificationError::Unavailable)
    }
    async fn list(
        &self,
        user_id: Uuid,
        after: Option<Uuid>,
        limit: u16,
    ) -> NotificationResult<NotificationPage> {
        let mut rows = sqlx::query_as::<_, Row>(&format!("SELECT {COLUMNS} FROM notifications WHERE user_id=$1 AND ($2::uuid IS NULL OR id<$2) ORDER BY id DESC LIMIT $3"))
            .bind(user_id).bind(after).bind(i64::from(limit)+1).fetch_all(&self.pool).await.map_err(|_| NotificationError::Unavailable)?;
        let more = rows.len() > usize::from(limit);
        if more {
            rows.truncate(usize::from(limit));
        }
        let next_cursor = if more {
            rows.last().map(|v| v.id)
        } else {
            None
        };
        let unread_count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM notifications WHERE user_id=$1 AND read_at IS NULL",
        )
        .bind(user_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|_| NotificationError::Unavailable)?;
        Ok(NotificationPage {
            items: rows.into_iter().map(domain).collect(),
            next_cursor,
            unread_count: unread_count.try_into().unwrap_or(0),
        })
    }
    async fn mark_read(&self, user_id: Uuid, id: Uuid) -> NotificationResult<Notification> {
        sqlx::query("UPDATE notifications SET read_at=COALESCE(read_at,clock_timestamp()) WHERE id=$1 AND user_id=$2").bind(id).bind(user_id).execute(&self.pool).await.map_err(|_| NotificationError::Unavailable)?;
        sqlx::query_as::<_, Row>(&format!(
            "SELECT {COLUMNS} FROM notifications WHERE id=$1 AND user_id=$2"
        ))
        .bind(id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|_| NotificationError::Unavailable)?
        .map(domain)
        .ok_or(NotificationError::NotFound)
    }
    async fn mark_all_read(&self, user_id: Uuid) -> NotificationResult<u64> {
        let result = sqlx::query("UPDATE notifications SET read_at=clock_timestamp() WHERE user_id=$1 AND read_at IS NULL").bind(user_id).execute(&self.pool).await.map_err(|_| NotificationError::Unavailable)?;
        Ok(result.rows_affected())
    }
}
