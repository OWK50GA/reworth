use std::sync::Arc;

// use object_store::ObjectStore;
use redis::aio::ConnectionManager;
use sqlx::PgPool;

use crate::config::Config;

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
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
        // storage: Arc<dyn ObjectStore>,
    ) -> Self {
        Self {
            config: Arc::new(config),
            db,
            redis,
            // storage,
        }
    }
}
