use crate::{
    auth::AuthService,
    guest::{GuestError, GuestSessionService},
    handlers::auth::AuthenticatedUser,
};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, FromRef, State},
    http::{HeaderMap, StatusCode, header},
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
#[utoipa::path(
    post,
    path="/v1/guest/session/revoke",
    params(("X-Guest-Session"=String,Header,description="Guest secret to revoke")),
    responses((status=204),(status=400),(status=404),(status=409),(status=503)),
    tag="Guests"
)]
pub async fn revoke(
    State(service): State<Arc<GuestSessionService>>,
    headers: HeaderMap,
) -> Response {
    if headers.get_all("x-guest-session").iter().count() != 1 {
        return response(
            StatusCode::BAD_REQUEST,
            serde_json::json!({"message":"X-Guest-Session is required","status":"400"}),
        );
    }
    let Some(secret) = headers
        .get("x-guest-session")
        .and_then(|value| value.to_str().ok())
    else {
        return response(
            StatusCode::BAD_REQUEST,
            serde_json::json!({"message":"X-Guest-Session is required","status":"400"}),
        );
    };
    match service.revoke(secret).await {
        Ok(()) => (
            StatusCode::NO_CONTENT,
            [(header::CACHE_CONTROL, "no-store")],
        )
            .into_response(),
        Err(GuestError::Invalid) => response(
            StatusCode::NOT_FOUND,
            serde_json::json!({"message":"invalid or expired guest session","status":"404"}),
        ),
        Err(GuestError::ActiveTransaction) => response(
            StatusCode::CONFLICT,
            serde_json::json!({"message":"guest session has an active checkout","status":"409"}),
        ),
        Err(_) => response(
            StatusCode::SERVICE_UNAVAILABLE,
            serde_json::json!({"message":"guest session unavailable","status":"503"}),
        ),
    }
}
#[derive(Clone)]
pub struct GuestState {
    pub auth: Arc<AuthService>,
    pub service: Arc<GuestSessionService>,
}
impl FromRef<GuestState> for Arc<AuthService> {
    fn from_ref(state: &GuestState) -> Self {
        state.auth.clone()
    }
}
impl FromRef<GuestState> for Arc<GuestSessionService> {
    fn from_ref(state: &GuestState) -> Self {
        state.service.clone()
    }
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
#[derive(Serialize, utoipa::ToSchema)]
pub struct GuestLinkResponse {
    pub session_id: uuid::Uuid,
    pub migrated_notifications: u64,
}
#[utoipa::path(
    post,
    path="/v1/guest/session/link",
    params(("X-Guest-Session"=String,Header,description="Guest secret to merge into the authenticated account")),
    responses((status=200,body=GuestLinkResponse),(status=400),(status=401),(status=404),(status=409),(status=503)),
    security(("bearerAuth"=[])),
    tag="Guests"
)]
pub async fn link(
    AuthenticatedUser(user): AuthenticatedUser,
    State(state): State<GuestState>,
    headers: HeaderMap,
) -> Response {
    if headers.get_all("x-guest-session").iter().count() != 1 {
        return response(
            StatusCode::BAD_REQUEST,
            serde_json::json!({"message":"X-Guest-Session is required","status":"400"}),
        );
    }
    let Some(secret) = headers
        .get("x-guest-session")
        .and_then(|value| value.to_str().ok())
    else {
        return response(
            StatusCode::BAD_REQUEST,
            serde_json::json!({"message":"X-Guest-Session is required","status":"400"}),
        );
    };
    match state.service.link_to_account(secret, user.id).await {
        Ok(result) => response(
            StatusCode::OK,
            GuestLinkResponse {
                session_id: result.session_id,
                migrated_notifications: result.migrated_notifications,
            },
        ),
        Err(GuestError::Invalid) => response(
            StatusCode::NOT_FOUND,
            serde_json::json!({"message":"invalid or expired guest session","status":"404"}),
        ),
        Err(GuestError::Conflict) => response(
            StatusCode::CONFLICT,
            serde_json::json!({"message":"guest session is linked to another account","status":"409"}),
        ),
        Err(_) => response(
            StatusCode::SERVICE_UNAVAILABLE,
            serde_json::json!({"message":"guest session unavailable","status":"503"}),
        ),
    }
}
pub fn router<S>(state: GuestState) -> Router<S> {
    Router::new()
        .route("/v1/guest/session", post(create))
        .route("/v1/guest/session/link", post(link))
        .route("/v1/guest/session/revoke", post(revoke))
        .layer(DefaultBodyLimit::max(4 * 1024))
        .with_state(state)
}
