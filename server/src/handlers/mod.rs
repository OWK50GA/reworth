use axum::{Router, routing::get};

use crate::{handlers::health::health, state::AppState};

pub mod health;

pub fn health_routers() -> Router<AppState> {
    Router::new().route("/", get(health))
}

pub mod auth;

pub mod guest;
pub mod marketplace;
pub mod notifications;
pub mod preferences;
