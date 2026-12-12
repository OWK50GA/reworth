use std::sync::Arc;

// use object_store::ObjectStore;
use redis::aio::ConnectionManager;
use sqlx::PgPool;

use crate::config::Config;

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub auth: Arc<crate::auth::AuthService>,
    pub trades: Arc<crate::trade::TradeService>,
    pub db: PgPool,
    pub redis: redis::aio::ConnectionManager,
    // pub storage: Arc<dyn ObjectStore>,
    // pub jobs: Arc<JobClient>
}

impl AppState {
    pub fn new(
        config: Config,
        db: PgPool,
        redis: ConnectionManager,
        trades: Arc<crate::trade::TradeService>,
        // storage: Arc<dyn ObjectStore>,
    ) -> crate::error::HttpResult<Self> {
        let auth = Arc::new(
            crate::auth::AuthService::new(
                Arc::new(crate::adapters::postgres_accounts::PostgresAccountStore::new(db.clone())),
                config.jwt_access_secret.as_bytes(),
            )
            .map_err(|error| crate::error::AppError::Config(error.to_string()))?,
        );
        Ok(Self {
            auth,
            trades,
            config: Arc::new(config),
            db,
            redis,
            // storage,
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
