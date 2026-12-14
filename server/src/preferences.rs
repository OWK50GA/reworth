use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, sync::Arc};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum OnboardingStatus {
    NotStarted,
    InProgress,
    Completed,
    Skipped,
}

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Onboarding {
    pub version: u32,
    pub status: OnboardingStatus,
    pub completed_at: Option<String>,
    pub skipped_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Preferences {
    pub city: Option<String>,
    pub timezone: Option<String>,
    pub currency: Option<String>,
    pub categories: Vec<String>,
    pub merchant_ids: Vec<Uuid>,
    pub minimum_price: Option<String>,
    pub maximum_price: Option<String>,
    pub availability_alerts_enabled: bool,
    pub push_alerts_enabled: bool,
    pub email_alerts_enabled: bool,
    pub quiet_hours_start: Option<String>,
    pub quiet_hours_end: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum PreferencesError {
    #[error("invalid preferences: {0}")]
    Invalid(&'static str),
    #[error("preferences unavailable")]
    Unavailable,
}
pub type PreferencesResult<T> = Result<T, PreferencesError>;

#[async_trait]
pub trait PreferencesStore: Send + Sync {
    async fn onboarding(&self, user_id: Uuid) -> PreferencesResult<Onboarding>;
    async fn save_onboarding(
        &self,
        user_id: Uuid,
        version: u32,
        status: OnboardingStatus,
    ) -> PreferencesResult<Onboarding>;
    async fn preferences(&self, user_id: Uuid) -> PreferencesResult<Preferences>;
    async fn save_preferences(
        &self,
        user_id: Uuid,
        preferences: Preferences,
    ) -> PreferencesResult<Preferences>;
}

pub struct PreferencesService {
    store: Arc<dyn PreferencesStore>,
}
impl PreferencesService {
    pub fn new(store: Arc<dyn PreferencesStore>) -> Self {
        Self { store }
    }
    pub async fn onboarding(&self, user_id: Uuid) -> PreferencesResult<Onboarding> {
        self.store.onboarding(user_id).await
    }
    pub async fn save_onboarding(
        &self,
        user_id: Uuid,
        version: u32,
        status: OnboardingStatus,
    ) -> PreferencesResult<Onboarding> {
        if version == 0 {
            return Err(PreferencesError::Invalid(
                "version must be greater than zero",
            ));
        }
        self.store.save_onboarding(user_id, version, status).await
    }
    pub async fn preferences(&self, user_id: Uuid) -> PreferencesResult<Preferences> {
        self.store.preferences(user_id).await
    }
    pub async fn save_preferences(
        &self,
        user_id: Uuid,
        preferences: Preferences,
    ) -> PreferencesResult<Preferences> {
        validate(&preferences)?;
        self.store.save_preferences(user_id, preferences).await
    }
}

fn validate(value: &Preferences) -> PreferencesResult<()> {
    if value
        .city
        .as_ref()
        .is_some_and(|v| v.trim().is_empty() || v.len() > 120)
    {
        return Err(PreferencesError::Invalid(
            "city must be 1 to 120 characters",
        ));
    }
    if value
        .timezone
        .as_ref()
        .is_some_and(|v| v.trim().is_empty() || v.len() > 64)
    {
        return Err(PreferencesError::Invalid(
            "timezone must be 1 to 64 characters",
        ));
    }
    if value
        .currency
        .as_ref()
        .is_some_and(|v| v.len() != 3 || !v.bytes().all(|c| c.is_ascii_uppercase()))
    {
        return Err(PreferencesError::Invalid(
            "currency must be a three-letter uppercase code",
        ));
    }
    if value.categories.len() > 20
        || value
            .categories
            .iter()
            .any(|v| v.trim().is_empty() || v.len() > 50)
    {
        return Err(PreferencesError::Invalid(
            "categories must contain at most 20 non-empty values of 50 characters",
        ));
    }
    let unique: HashSet<_> = value.categories.iter().collect();
    if unique.len() != value.categories.len() {
        return Err(PreferencesError::Invalid(
            "categories must not contain duplicates",
        ));
    }
    if value.merchant_ids.len() > 100 {
        return Err(PreferencesError::Invalid(
            "merchant_ids must contain at most 100 values",
        ));
    }
    for price in [&value.minimum_price, &value.maximum_price]
        .into_iter()
        .flatten()
    {
        if price.is_empty() || !price.bytes().all(|c| c.is_ascii_digit()) {
            return Err(PreferencesError::Invalid(
                "prices must be non-negative decimal integers",
            ));
        }
    }
    match (&value.quiet_hours_start, &value.quiet_hours_end) {
        (Some(start), Some(end)) if valid_time(start) && valid_time(end) => {}
        (None, None) => {}
        _ => {
            return Err(PreferencesError::Invalid(
                "quiet hours must be HH:MM values supplied together",
            ));
        }
    }
    Ok(())
}
fn valid_time(value: &str) -> bool {
    let mut p = value.split(':');
    let (Some(h), Some(m), None) = (p.next(), p.next(), p.next()) else {
        return false;
    };
    h.len() == 2
        && m.len() == 2
        && h.parse::<u8>().is_ok_and(|v| v < 24)
        && m.parse::<u8>().is_ok_and(|v| v < 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_invalid_preferences() {
        let p = Preferences {
            city: None,
            timezone: None,
            currency: Some("usd".into()),
            categories: vec![],
            merchant_ids: vec![],
            minimum_price: None,
            maximum_price: None,
            availability_alerts_enabled: true,
            push_alerts_enabled: false,
            email_alerts_enabled: false,
            quiet_hours_start: None,
            quiet_hours_end: None,
        };
        assert!(validate(&p).is_err());
    }
}
