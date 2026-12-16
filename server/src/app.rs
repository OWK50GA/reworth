use std::time::Duration;

#[cfg(feature = "swagger-ui")]
use crate::openapi::ApiDoc;
use axum::{Router, body::Body, http::Request, middleware, response::Response, routing::get};
use tower_http::trace::TraceLayer;
use tracing::Span;
#[cfg(feature = "swagger-ui")]
use utoipa::OpenApi;
#[cfg(feature = "swagger-ui")]
use utoipa_swagger_ui::SwaggerUi;

use crate::{
    error::HttpResult,
    handlers::health::{health, ready},
    middleware::{rate_limit, request_id},
    state::AppState,
};

pub fn build_app(state: AppState) -> HttpResult<Router> {
    let trace_layer = TraceLayer::new_for_http()
        .make_span_with(|request: &Request<Body>| {
            tracing::info_span!(
                "http_request",
                method = %request.method(),
                uri = %request.uri(),
            )
        })
        .on_response(
            |response: &Response<Body>, latency: Duration, _span: &Span| {
                tracing::info!(
                    status = response.status().as_u16(),
                    latency_ms = latency.as_millis() as u64,
                    "request completed"
                );
            },
        );

    let cors = crate::middleware::cors::layer(&state.config)?;

    let app = Router::new()
        .route("/health", get(health))
        .route("/health/ready", get(ready))
        .merge(crate::handlers::auth::router(state.auth.clone()))
        .merge(crate::handlers::marketplace::router(
            crate::handlers::marketplace::MarketplaceState {
                auth: state.auth.clone(),
                service: state.marketplace.clone(),
                guests: state.guests.clone(),
            },
        ));
    let app = app.merge(crate::handlers::preferences::router(
        crate::handlers::preferences::PreferencesState {
            auth: state.auth.clone(),
            service: state.preferences.clone(),
        },
    ));
    let app = app.merge(crate::handlers::notifications::router(
        crate::handlers::notifications::NotificationState {
            auth: state.auth.clone(),
            service: state.notifications.clone(),
            guests: state.guests.clone(),
        },
    ));
    let app = app.merge(crate::handlers::guest::router(
        crate::handlers::guest::GuestState {
            auth: state.auth.clone(),
            service: state.guests.clone(),
        },
    ));

    #[cfg(feature = "swagger-ui")]
    let app = app.merge(SwaggerUi::new("/api-docs").url("/openapi.json", ApiDoc::openapi()));

    Ok(app
        .layer(middleware::from_fn_with_state(
            state.clone(),
            rate_limit::rate_limit,
        ))
        .layer(cors)
        .layer(trace_layer)
        .layer(middleware::from_fn(request_id::request_id))
        .with_state(state))
}
