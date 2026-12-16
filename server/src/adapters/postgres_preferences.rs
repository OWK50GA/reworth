use crate::preferences::*;
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

#[derive(Clone)]
pub struct PostgresPreferencesStore {
    pool: PgPool,
}
impl PostgresPreferencesStore {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}
#[derive(FromRow)]
struct OnboardingRow {
    version: i32,
    status: String,
    completed_at: Option<DateTime<Utc>>,
    skipped_at: Option<DateTime<Utc>>,
}
#[derive(FromRow)]
struct PreferencesRow {
    city: Option<String>,
    timezone: Option<String>,
    currency: Option<String>,
    categories: serde_json::Value,
    merchant_ids: serde_json::Value,
    minimum_price: Option<String>,
    maximum_price: Option<String>,
    availability_alerts_enabled: bool,
    push_alerts_enabled: bool,
    email_alerts_enabled: bool,
    quiet_hours_start: Option<String>,
    quiet_hours_end: Option<String>,
}
#[derive(FromRow)]
struct SavedSearchRow {
    id: Uuid,
    name: Option<String>,
    city: Option<String>,
    currency: Option<String>,
    categories: serde_json::Value,
    merchant_ids: serde_json::Value,
    minimum_price: Option<String>,
    maximum_price: Option<String>,
    intended_redemption_at: Option<DateTime<Utc>>,
    availability_only: bool,
    enabled: bool,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}
fn status(value: &str) -> PreferencesResult<OnboardingStatus> {
    match value {
        "not_started" => Ok(OnboardingStatus::NotStarted),
        "in_progress" => Ok(OnboardingStatus::InProgress),
        "completed" => Ok(OnboardingStatus::Completed),
        "skipped" => Ok(OnboardingStatus::Skipped),
        _ => Err(PreferencesError::Unavailable),
    }
}
fn onboarding(row: OnboardingRow) -> PreferencesResult<Onboarding> {
    Ok(Onboarding {
        version: row
            .version
            .try_into()
            .map_err(|_| PreferencesError::Unavailable)?,
        status: status(&row.status)?,
        completed_at: row.completed_at.map(|v| v.to_rfc3339()),
        skipped_at: row.skipped_at.map(|v| v.to_rfc3339()),
    })
}
fn preferences(row: PreferencesRow) -> PreferencesResult<Preferences> {
    Ok(Preferences {
        city: row.city,
        timezone: row.timezone,
        currency: row.currency,
        categories: serde_json::from_value(row.categories)
            .map_err(|_| PreferencesError::Unavailable)?,
        merchant_ids: serde_json::from_value(row.merchant_ids)
            .map_err(|_| PreferencesError::Unavailable)?,
        minimum_price: row.minimum_price,
        maximum_price: row.maximum_price,
        availability_alerts_enabled: row.availability_alerts_enabled,
        push_alerts_enabled: row.push_alerts_enabled,
        email_alerts_enabled: row.email_alerts_enabled,
        quiet_hours_start: row.quiet_hours_start,
        quiet_hours_end: row.quiet_hours_end,
    })
}
fn saved_search(row: SavedSearchRow) -> PreferencesResult<SavedSearch> {
    Ok(SavedSearch {
        id: row.id,
        name: row.name,
        city: row.city,
        currency: row.currency,
        categories: serde_json::from_value(row.categories)
            .map_err(|_| PreferencesError::Unavailable)?,
        merchant_ids: serde_json::from_value(row.merchant_ids)
            .map_err(|_| PreferencesError::Unavailable)?,
        minimum_price: row.minimum_price,
        maximum_price: row.maximum_price,
        intended_redemption_at: row.intended_redemption_at.map(|v| v.to_rfc3339()),
        availability_only: row.availability_only,
        enabled: row.enabled,
        created_at: row.created_at.to_rfc3339(),
        updated_at: row.updated_at.to_rfc3339(),
    })
}
fn parse_timestamp(value: Option<&str>) -> Option<DateTime<Utc>> {
    value
        .and_then(|value| DateTime::parse_from_rfc3339(value).ok())
        .map(|value| value.with_timezone(&Utc))
}
#[async_trait]
impl PreferencesStore for PostgresPreferencesStore {
    async fn onboarding(&self, user_id: Uuid) -> PreferencesResult<Onboarding> {
        sqlx::query("INSERT INTO user_onboarding (user_id) VALUES ($1) ON CONFLICT DO NOTHING")
            .bind(user_id)
            .execute(&self.pool)
            .await
            .map_err(|_| PreferencesError::Unavailable)?;
        sqlx::query_as::<_, OnboardingRow>(
            "SELECT version,status,completed_at,skipped_at FROM user_onboarding WHERE user_id=$1",
        )
        .bind(user_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|_| PreferencesError::Unavailable)
        .and_then(onboarding)
    }
    async fn save_onboarding(
        &self,
        user_id: Uuid,
        version: u32,
        value: OnboardingStatus,
    ) -> PreferencesResult<Onboarding> {
        let status = match value {
            OnboardingStatus::NotStarted => "not_started",
            OnboardingStatus::InProgress => "in_progress",
            OnboardingStatus::Completed => "completed",
            OnboardingStatus::Skipped => "skipped",
        };
        sqlx::query_as::<_, OnboardingRow>("INSERT INTO user_onboarding (user_id,version,status,completed_at,skipped_at) VALUES ($1,$2,$3,CASE WHEN $3='completed' THEN now() END,CASE WHEN $3='skipped' THEN now() END) ON CONFLICT (user_id) DO UPDATE SET version=GREATEST(user_onboarding.version,EXCLUDED.version),status=CASE WHEN EXCLUDED.version >= user_onboarding.version THEN EXCLUDED.status ELSE user_onboarding.status END,completed_at=CASE WHEN EXCLUDED.version < user_onboarding.version THEN user_onboarding.completed_at WHEN user_onboarding.version=EXCLUDED.version AND user_onboarding.status=EXCLUDED.status THEN user_onboarding.completed_at ELSE EXCLUDED.completed_at END,skipped_at=CASE WHEN EXCLUDED.version < user_onboarding.version THEN user_onboarding.skipped_at WHEN user_onboarding.version=EXCLUDED.version AND user_onboarding.status=EXCLUDED.status THEN user_onboarding.skipped_at ELSE EXCLUDED.skipped_at END,updated_at=now() RETURNING version,status,completed_at,skipped_at")
            .bind(user_id)
            .bind(i32::try_from(version).map_err(|_| PreferencesError::Invalid("version is too large"))?)
            .bind(status)
            .fetch_one(&self.pool)
            .await
            .map_err(|_| PreferencesError::Unavailable)
            .and_then(onboarding)
    }
    async fn preferences(&self, user_id: Uuid) -> PreferencesResult<Preferences> {
        sqlx::query("INSERT INTO user_preferences (user_id) VALUES ($1) ON CONFLICT DO NOTHING")
            .bind(user_id)
            .execute(&self.pool)
            .await
            .map_err(|_| PreferencesError::Unavailable)?;
        sqlx::query_as::<_, PreferencesRow>("SELECT city,timezone,currency,categories,merchant_ids,minimum_price,maximum_price,availability_alerts_enabled,push_alerts_enabled,email_alerts_enabled,quiet_hours_start,quiet_hours_end FROM user_preferences WHERE user_id=$1").bind(user_id).fetch_one(&self.pool).await.map_err(|_| PreferencesError::Unavailable).and_then(preferences)
    }
    async fn save_preferences(
        &self,
        user_id: Uuid,
        value: Preferences,
    ) -> PreferencesResult<Preferences> {
        let categories =
            serde_json::to_value(&value.categories).map_err(|_| PreferencesError::Unavailable)?;
        let merchants =
            serde_json::to_value(&value.merchant_ids).map_err(|_| PreferencesError::Unavailable)?;
        sqlx::query_as::<_, PreferencesRow>("INSERT INTO user_preferences (user_id,city,timezone,currency,categories,merchant_ids,minimum_price,maximum_price,availability_alerts_enabled,push_alerts_enabled,email_alerts_enabled,quiet_hours_start,quiet_hours_end) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13) ON CONFLICT (user_id) DO UPDATE SET city=EXCLUDED.city,timezone=EXCLUDED.timezone,currency=EXCLUDED.currency,categories=EXCLUDED.categories,merchant_ids=EXCLUDED.merchant_ids,minimum_price=EXCLUDED.minimum_price,maximum_price=EXCLUDED.maximum_price,availability_alerts_enabled=EXCLUDED.availability_alerts_enabled,push_alerts_enabled=EXCLUDED.push_alerts_enabled,email_alerts_enabled=EXCLUDED.email_alerts_enabled,quiet_hours_start=EXCLUDED.quiet_hours_start,quiet_hours_end=EXCLUDED.quiet_hours_end,updated_at=now() RETURNING city,timezone,currency,categories,merchant_ids,minimum_price,maximum_price,availability_alerts_enabled,push_alerts_enabled,email_alerts_enabled,quiet_hours_start,quiet_hours_end")
            .bind(user_id)
            .bind(&value.city)
            .bind(&value.timezone)
            .bind(&value.currency)
            .bind(categories)
            .bind(merchants)
            .bind(&value.minimum_price)
            .bind(&value.maximum_price)
            .bind(value.availability_alerts_enabled)
            .bind(value.push_alerts_enabled)
            .bind(value.email_alerts_enabled)
            .bind(&value.quiet_hours_start)
            .bind(&value.quiet_hours_end)
            .fetch_one(&self.pool)
            .await
            .map_err(|_| PreferencesError::Unavailable)
            .and_then(preferences)
    }
    async fn saved_searches(&self, user_id: Uuid) -> PreferencesResult<Vec<SavedSearch>> {
        sqlx::query_as::<_, SavedSearchRow>("SELECT id,name,city,currency,categories,merchant_ids,minimum_price,maximum_price,intended_redemption_at,availability_only,enabled,created_at,updated_at FROM saved_searches WHERE user_id=$1 ORDER BY created_at,id")
            .bind(user_id).fetch_all(&self.pool).await.map_err(|_| PreferencesError::Unavailable)?.into_iter().map(saved_search).collect()
    }
    async fn create_saved_search(
        &self,
        user_id: Uuid,
        value: SavedSearchInput,
    ) -> PreferencesResult<SavedSearch> {
        let id = Uuid::new_v4();
        let categories =
            serde_json::to_value(&value.categories).map_err(|_| PreferencesError::Unavailable)?;
        let merchants =
            serde_json::to_value(&value.merchant_ids).map_err(|_| PreferencesError::Unavailable)?;
        sqlx::query_as::<_, SavedSearchRow>("INSERT INTO saved_searches (id,user_id,name,city,currency,categories,merchant_ids,minimum_price,maximum_price,intended_redemption_at,availability_only,enabled) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12) RETURNING id,name,city,currency,categories,merchant_ids,minimum_price,maximum_price,intended_redemption_at,availability_only,enabled,created_at,updated_at")
            .bind(id)
            .bind(user_id)
            .bind(value.name)
            .bind(value.city)
            .bind(value.currency)
            .bind(categories)
            .bind(merchants)
            .bind(value.minimum_price)
            .bind(value.maximum_price)
            .bind(parse_timestamp(value.intended_redemption_at.as_deref()))
            .bind(value.availability_only)
            .bind(value.enabled)
            .fetch_one(&self.pool)
            .await
            .map_err(|_| PreferencesError::Unavailable)
            .and_then(saved_search)
    }
    async fn update_saved_search(
        &self,
        user_id: Uuid,
        id: Uuid,
        value: SavedSearchInput,
    ) -> PreferencesResult<SavedSearch> {
        let categories =
            serde_json::to_value(&value.categories).map_err(|_| PreferencesError::Unavailable)?;
        let merchants =
            serde_json::to_value(&value.merchant_ids).map_err(|_| PreferencesError::Unavailable)?;
        sqlx::query_as::<_, SavedSearchRow>("UPDATE saved_searches SET name=$3,city=$4,currency=$5,categories=$6,merchant_ids=$7,minimum_price=$8,maximum_price=$9,intended_redemption_at=$10,availability_only=$11,enabled=$12,updated_at=now() WHERE user_id=$1 AND id=$2 RETURNING id,name,city,currency,categories,merchant_ids,minimum_price,maximum_price,intended_redemption_at,availability_only,enabled,created_at,updated_at")
            .bind(user_id)
            .bind(id)
            .bind(value.name)
            .bind(value.city)
            .bind(value.currency)
            .bind(categories)
            .bind(merchants)
            .bind(value.minimum_price)
            .bind(value.maximum_price)
            .bind(parse_timestamp(value.intended_redemption_at.as_deref()))
            .bind(value.availability_only)
            .bind(value.enabled)
            .fetch_one(&self.pool)
            .await
            .map_err(|error| match error {
                sqlx::Error::RowNotFound => PreferencesError::NotFound,
                _ => PreferencesError::Unavailable,
            })
            .and_then(saved_search)
    }
    async fn delete_saved_search(&self, user_id: Uuid, id: Uuid) -> PreferencesResult<()> {
        sqlx::query("DELETE FROM saved_searches WHERE user_id=$1 AND id=$2")
            .bind(user_id)
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|_| PreferencesError::Unavailable)?;
        Ok(())
    }
}
