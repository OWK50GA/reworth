use crate::{
    auth::AuthService,
    handlers::auth::AuthenticatedUser,
    notifications::{NotificationError, NotificationService},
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
}
impl FromRef<NotificationState> for Arc<AuthService> {
    fn from_ref(state: &NotificationState) -> Self {
        state.auth.clone()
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
#[utoipa::path(get,path="/v1/me/notifications",params(("limit"=Option<u16>,Query,description="1–100, default 20"),("after"=Option<Uuid>,Query)),responses((status=200,body=crate::notifications::NotificationPage),(status=401),(status=422),(status=503)),security(("bearerAuth"=[])),tag="Notifications")]
pub async fn list(
    AuthenticatedUser(user): AuthenticatedUser,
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
    match state
        .service
        .list(user.id, query.after, query.limit.unwrap_or(20))
        .await
    {
        Ok(v) => response(StatusCode::OK, v),
        Err(e) => error(e),
    }
}
#[utoipa::path(post,path="/v1/me/notifications/{id}/read",params(("id"=Uuid,Path)),responses((status=200,body=crate::notifications::Notification),(status=401),(status=404),(status=422,description="Invalid notification ID"),(status=503)),security(("bearerAuth"=[])),tag="Notifications")]
pub async fn mark_read(
    AuthenticatedUser(user): AuthenticatedUser,
    State(state): State<NotificationState>,
    path: Result<Path<Uuid>, PathRejection>,
) -> Response {
    let Path(id) = match path {
        Ok(path) => path,
        Err(_) => return error(NotificationError::Invalid("notification ID must be a UUID")),
    };
    match state.service.mark_read(user.id, id).await {
        Ok(v) => response(StatusCode::OK, v),
        Err(e) => error(e),
    }
}
#[utoipa::path(post,path="/v1/me/notifications/read-all",responses((status=200,body=MarkAllResponse),(status=401),(status=503)),security(("bearerAuth"=[])),tag="Notifications")]
pub async fn mark_all_read(
    AuthenticatedUser(user): AuthenticatedUser,
    State(state): State<NotificationState>,
) -> Response {
    match state.service.mark_all_read(user.id).await {
        Ok(v) => response(StatusCode::OK, MarkAllResponse { marked_read: v }),
        Err(e) => error(e),
    }
}
pub fn router<S>(state: NotificationState) -> Router<S> {
    Router::new()
        .route("/v1/me/notifications", get(list))
        .route("/v1/me/notifications/{id}/read", post(mark_read))
        .route("/v1/me/notifications/read-all", post(mark_all_read))
        .layer(DefaultBodyLimit::max(8 * 1024))
        .with_state(state)
}
