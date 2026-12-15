use crate::guest::GuestSessionService;
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::post,
};
use serde::Serialize;
use std::sync::Arc;

#[derive(Serialize, utoipa::ToSchema)]
pub struct GuestSessionResponse {
    pub session_id: uuid::Uuid,
    pub guest_session: String,
    pub expires_at: String,
}
fn response<T: Serialize>(status: StatusCode, body: T) -> Response {
    (status, [(header::CACHE_CONTROL, "no-store")], Json(body)).into_response()
}
#[utoipa::path(post,path="/v1/guest/session",responses((status=201,body=GuestSessionResponse),(status=503)),tag="Guests")]
pub async fn create(State(service): State<Arc<GuestSessionService>>) -> Response {
    match service.create().await {
        Ok((session, secret)) => response(
            StatusCode::CREATED,
            GuestSessionResponse {
                session_id: session.id,
                guest_session: secret,
                expires_at: session.expires_at.to_rfc3339(),
            },
        ),
        Err(_) => response(
            StatusCode::SERVICE_UNAVAILABLE,
            serde_json::json!({"message":"guest sessions unavailable","status":"503"}),
        ),
    }
}
pub fn router<S>(service: Arc<GuestSessionService>) -> Router<S> {
    Router::new()
        .route("/v1/guest/session", post(create))
        .layer(DefaultBodyLimit::max(4 * 1024))
        .with_state(service)
}
