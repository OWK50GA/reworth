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
        sqlx::query("INSERT INTO user_onboarding (user_id,version,status,completed_at,skipped_at) VALUES ($1,$2,$3,CASE WHEN $3='completed' THEN now() END,CASE WHEN $3='skipped' THEN now() END) ON CONFLICT (user_id) DO UPDATE SET version=EXCLUDED.version,status=EXCLUDED.status,completed_at=EXCLUDED.completed_at,skipped_at=EXCLUDED.skipped_at,updated_at=now()").bind(user_id).bind(i32::try_from(version).map_err(|_| PreferencesError::Invalid("version is too large"))?).bind(status).execute(&self.pool).await.map_err(|_| PreferencesError::Unavailable)?;
        self.onboarding(user_id).await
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
        sqlx::query("INSERT INTO user_preferences (user_id,city,timezone,currency,categories,merchant_ids,minimum_price,maximum_price,availability_alerts_enabled,push_alerts_enabled,email_alerts_enabled,quiet_hours_start,quiet_hours_end) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13) ON CONFLICT (user_id) DO UPDATE SET city=EXCLUDED.city,timezone=EXCLUDED.timezone,currency=EXCLUDED.currency,categories=EXCLUDED.categories,merchant_ids=EXCLUDED.merchant_ids,minimum_price=EXCLUDED.minimum_price,maximum_price=EXCLUDED.maximum_price,availability_alerts_enabled=EXCLUDED.availability_alerts_enabled,push_alerts_enabled=EXCLUDED.push_alerts_enabled,email_alerts_enabled=EXCLUDED.email_alerts_enabled,quiet_hours_start=EXCLUDED.quiet_hours_start,quiet_hours_end=EXCLUDED.quiet_hours_end,updated_at=now()").bind(user_id).bind(&value.city).bind(&value.timezone).bind(&value.currency).bind(categories).bind(merchants).bind(&value.minimum_price).bind(&value.maximum_price).bind(value.availability_alerts_enabled).bind(value.push_alerts_enabled).bind(value.email_alerts_enabled).bind(&value.quiet_hours_start).bind(&value.quiet_hours_end).execute(&self.pool).await.map_err(|_| PreferencesError::Unavailable)?;
        self.preferences(user_id).await
    }
}
