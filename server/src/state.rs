use std::sync::Arc;

use redis::aio::ConnectionManager;
use sqlx::PgPool;

use crate::config::Config;

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub auth: Arc<crate::auth::AuthService>,
    pub trades: Arc<crate::trade::TradeService>,
    pub marketplace: Arc<crate::marketplace::MarketplaceService>,
    pub preferences: Arc<crate::preferences::PreferencesService>,
    pub notifications: Arc<crate::notifications::NotificationService>,
    pub guests: Arc<crate::guest::GuestSessionService>,
    pub db: PgPool,
    pub redis: redis::aio::ConnectionManager,
    // pub jobs: Arc<JobClient>
}

impl AppState {
    pub fn new(
        config: Config,
        db: PgPool,
        redis: ConnectionManager,
        trades: Arc<crate::trade::TradeService>,
    ) -> crate::error::HttpResult<Self> {
        let auth = Arc::new(
            crate::auth::AuthService::new(
                Arc::new(crate::adapters::postgres_accounts::PostgresAccountStore::new(db.clone())),
                config.jwt_access_secret.as_bytes(),
            )
            .map_err(|error| crate::error::AppError::Config(error.to_string()))?,
        );
        let credentials = Arc::new(crate::adapters::postgres::PostgresStore::new(db.clone()));
        let mut marketplace = crate::marketplace::MarketplaceService::with_credentials_and_metadata(
            Arc::new(
                crate::adapters::postgres_marketplace::PostgresMarketplaceRead::new(db.clone()),
            ),
            trades.clone(),
            credentials.clone(),
            Arc::new(
                crate::adapters::postgres_offer_metadata::PostgresOfferMetadataStore::new(
                    db.clone(),
                ),
            ),
        );
        marketplace = marketplace.with_merchant_offer_store(credentials);
        if let Some(base_url) = config.media_public_base_url.as_deref() {
            let urls = Arc::new(
                crate::storage::PublicMediaUrlStore::new(base_url)
                    .map_err(|error| crate::error::AppError::Config(error.to_string()))?,
            );
            marketplace = marketplace.with_media(Arc::new(
                crate::adapters::postgres_offer_media::PostgresOfferMediaStore::new(
                    db.clone(),
                    urls,
                ),
            ));
        }
        let marketplace = Arc::new(marketplace);
        let preferences = Arc::new(crate::preferences::PreferencesService::new(Arc::new(
            crate::adapters::postgres_preferences::PostgresPreferencesStore::new(db.clone()),
        )));
        let notifications = Arc::new(crate::notifications::NotificationService::new(Arc::new(
            crate::adapters::postgres_notifications::PostgresNotificationStore::new(db.clone()),
        )));
        let guests = Arc::new(
            crate::guest::GuestSessionService::new(
                Arc::new(
                    crate::adapters::postgres_guest::PostgresGuestSessionStore::new(db.clone()),
                ),
                chrono::Duration::days(30),
            )
            .map_err(|error| crate::error::AppError::Config(error.to_string()))?,
        );
        Ok(Self {
            marketplace,
            preferences,
            notifications,
            guests,
            auth,
            trades,
            config: Arc::new(config),
            db,
            redis,
        })
    }
}

impl axum::extract::FromRef<AppState> for Arc<crate::auth::AuthService> {
    fn from_ref(state: &AppState) -> Self {
        state.auth.clone()
    }
}

impl axum::extract::FromRef<AppState> for Arc<crate::trade::TradeService> {
    fn from_ref(state: &AppState) -> Self {
        state.trades.clone()
    }
}

impl axum::extract::FromRef<AppState> for Arc<crate::guest::GuestSessionService> {
    fn from_ref(state: &AppState) -> Self {
        state.guests.clone()
    }
}
