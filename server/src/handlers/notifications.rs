use crate::{
    auth::AuthService,
    guest::GuestSessionService,
    notifications::{NotificationError, NotificationRecipient, NotificationService},
    principal::BuyerPrincipal,
};
use axum::{
    Json, Router,
    extract::{
        DefaultBodyLimit, FromRef, Path, Query, State,
        rejection::{PathRejection, QueryRejection},
    },
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::Deserialize;
use std::sync::Arc;
use uuid::Uuid;

#[derive(Clone)]
pub struct NotificationState {
    pub auth: Arc<AuthService>,
    pub service: Arc<NotificationService>,
    pub guests: Arc<GuestSessionService>,
}
impl FromRef<NotificationState> for Arc<AuthService> {
    fn from_ref(state: &NotificationState) -> Self {
        state.auth.clone()
    }
}
impl FromRef<NotificationState> for Arc<GuestSessionService> {
    fn from_ref(state: &NotificationState) -> Self {
        state.guests.clone()
    }
}
#[derive(Deserialize)]
pub struct Pagination {
    pub limit: Option<u16>,
    pub after: Option<Uuid>,
}
#[derive(serde::Serialize, utoipa::ToSchema)]
pub struct MarkAllResponse {
    pub marked_read: u64,
}
#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SavedNotificationRequest {
    pub notification_ids: Vec<Uuid>,
}
fn response<T: serde::Serialize>(status: StatusCode, value: T) -> Response {
    (status, [(header::CACHE_CONTROL, "no-store")], Json(value)).into_response()
}
fn error(error: NotificationError) -> Response {
    let (status, message) = match error {
        NotificationError::Invalid(m) => (StatusCode::UNPROCESSABLE_ENTITY, m),
        NotificationError::NotFound => (StatusCode::NOT_FOUND, "notification not found"),
        NotificationError::Unavailable => {
            (StatusCode::SERVICE_UNAVAILABLE, "notifications unavailable")
        }
    };
    response(
        status,
        serde_json::json!({"message":message,"status":status.as_u16().to_string()}),
    )
}
fn recipient(buyer: BuyerPrincipal) -> NotificationRecipient {
    match buyer {
        BuyerPrincipal::Account(user) => NotificationRecipient::Account(user.id),
        BuyerPrincipal::Guest(session) => NotificationRecipient::Guest(session.id),
    }
}
#[utoipa::path(get,path="/v1/me/notifications",params(("limit"=Option<u16>,Query,description="1–100, default 20"),("after"=Option<Uuid>,Query)),responses((status=200,body=crate::notifications::NotificationPage),(status=401),(status=422),(status=503)),security(("bearerAuth"=[])),tag="Notifications")]
pub async fn list(
    buyer: BuyerPrincipal,
    State(state): State<NotificationState>,
    query: Result<Query<Pagination>, QueryRejection>,
) -> Response {
    let Query(query) = match query {
        Ok(v) => v,
        Err(_) => {
            return error(NotificationError::Invalid(
                "invalid notification pagination",
            ));
        }
    };
    let recipient = recipient(buyer);
    match state
        .service
        .list(recipient, query.after, query.limit.unwrap_or(20))
        .await
    {
        Ok(v) => response(StatusCode::OK, v),
        Err(e) => error(e),
    }
}
#[utoipa::path(post,path="/v1/me/notifications/{id}/read",params(("id"=Uuid,Path)),responses((status=200,body=crate::notifications::Notification),(status=401),(status=404),(status=422,description="Invalid notification ID"),(status=503)),security(("bearerAuth"=[])),tag="Notifications")]
pub async fn mark_read(
    buyer: BuyerPrincipal,
    State(state): State<NotificationState>,
    path: Result<Path<Uuid>, PathRejection>,
) -> Response {
    let Path(id) = match path {
        Ok(path) => path,
        Err(_) => return error(NotificationError::Invalid("notification ID must be a UUID")),
    };
    let recipient = recipient(buyer);
    match state.service.mark_read(recipient, id).await {
        Ok(v) => response(StatusCode::OK, v),
        Err(e) => error(e),
    }
}
#[utoipa::path(post,path="/v1/me/notifications/read-all",responses((status=200,body=MarkAllResponse),(status=401),(status=503)),security(("bearerAuth"=[])),tag="Notifications")]
pub async fn mark_all_read(
    buyer: BuyerPrincipal,
    State(state): State<NotificationState>,
) -> Response {
    let recipient = recipient(buyer);
    match state.service.mark_all_read(recipient).await {
        Ok(v) => response(StatusCode::OK, MarkAllResponse { marked_read: v }),
        Err(e) => error(e),
    }
}
#[utoipa::path(
    post,
    path="/v1/me/notifications/sync",
    request_body=SavedNotificationRequest,
    responses((status=200,body=crate::notifications::NotificationSync),(status=401),(status=422),(status=503)),
    security(("bearerAuth"=[])),
    tag="Notifications"
)]
pub async fn sync_saved(
    buyer: BuyerPrincipal,
    State(state): State<NotificationState>,
    body: Result<Json<SavedNotificationRequest>, axum::extract::rejection::JsonRejection>,
) -> Response {
    let Json(request) = match body {
        Ok(value) => value,
        Err(_) => {
            return error(NotificationError::Invalid(
                "invalid notification synchronization body",
            ));
        }
    };
    match state
        .service
        .sync_saved(recipient(buyer), request.notification_ids)
        .await
    {
        Ok(value) => response(StatusCode::OK, value),
        Err(notification_error) => error(notification_error),
    }
}
#[utoipa::path(
    delete,
    path="/v1/me/notifications/{id}/saved",
    params(("id"=Uuid,Path)),
    responses((status=200,body=crate::notifications::Notification),(status=401),(status=404),(status=422),(status=503)),
    security(("bearerAuth"=[])),
    tag="Notifications"
)]
pub async fn unsave(
    buyer: BuyerPrincipal,
    State(state): State<NotificationState>,
    path: Result<Path<Uuid>, PathRejection>,
) -> Response {
    let Path(id) = match path {
        Ok(path) => path,
        Err(_) => return error(NotificationError::Invalid("notification ID must be a UUID")),
    };
    match state.service.unsave(recipient(buyer), id).await {
        Ok(value) => response(StatusCode::OK, value),
        Err(notification_error) => error(notification_error),
    }
}
pub fn router<S>(state: NotificationState) -> Router<S> {
    Router::new()
        .route("/v1/me/notifications", get(list))
        .route("/v1/me/notifications/{id}/read", post(mark_read))
        .route("/v1/me/notifications/read-all", post(mark_all_read))
        .route("/v1/me/notifications/sync", post(sync_saved))
        .route(
            "/v1/me/notifications/{id}/saved",
            axum::routing::delete(unsave),
        )
        .layer(DefaultBodyLimit::max(8 * 1024))
        .with_state(state)
}
