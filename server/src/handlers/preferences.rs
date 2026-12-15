use crate::{
    auth::AuthService,
    handlers::auth::AuthenticatedUser,
    preferences::{
        Onboarding, OnboardingStatus, Preferences, PreferencesError, PreferencesService,
        SavedSearch, SavedSearchInput,
    },
};
use axum::{
    Json, Router,
    extract::{
        DefaultBodyLimit, FromRef, Path, State,
        rejection::{JsonRejection, PathRejection},
    },
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, put},
};
use serde::Deserialize;
use std::sync::Arc;
use uuid::Uuid;

#[derive(Clone)]
pub struct PreferencesState {
    pub auth: Arc<AuthService>,
    pub service: Arc<PreferencesService>,
}
impl FromRef<PreferencesState> for Arc<AuthService> {
    fn from_ref(s: &PreferencesState) -> Self {
        s.auth.clone()
    }
}
#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct OnboardingUpdate {
    pub version: u32,
    pub status: OnboardingStatus,
}
#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PreferencesUpdate {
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
impl From<PreferencesUpdate> for Preferences {
    fn from(v: PreferencesUpdate) -> Self {
        Self {
            city: v.city,
            timezone: v.timezone,
            currency: v.currency,
            categories: v.categories,
            merchant_ids: v.merchant_ids,
            minimum_price: v.minimum_price,
            maximum_price: v.maximum_price,
            availability_alerts_enabled: v.availability_alerts_enabled,
            push_alerts_enabled: v.push_alerts_enabled,
            email_alerts_enabled: v.email_alerts_enabled,
            quiet_hours_start: v.quiet_hours_start,
            quiet_hours_end: v.quiet_hours_end,
        }
    }
}
fn response<T: serde::Serialize>(status: StatusCode, body: T) -> Response {
    (status, [(header::CACHE_CONTROL, "no-store")], Json(body)).into_response()
}
fn error(error: PreferencesError) -> Response {
    let (status, message) = match error {
        PreferencesError::Invalid(m) => (StatusCode::UNPROCESSABLE_ENTITY, m),
        PreferencesError::NotFound => (StatusCode::NOT_FOUND, "saved search not found"),
        PreferencesError::Unavailable => {
            (StatusCode::SERVICE_UNAVAILABLE, "preferences unavailable")
        }
    };
    response(
        status,
        serde_json::json!({"message":message,"status":status.as_u16().to_string()}),
    )
}
fn json<T: serde::de::DeserializeOwned>(
    body: Result<Json<T>, JsonRejection>,
) -> Result<T, Response> {
    body.map(|Json(v)| v).map_err(|_| {
        error(PreferencesError::Invalid(
            "invalid JSON request or unexpected fields",
        ))
    })
}
pub fn router<S>(state: PreferencesState) -> Router<S> {
    Router::new()
        .route("/v1/me/onboarding", get(get_onboarding).put(put_onboarding))
        .route(
            "/v1/me/preferences",
            get(get_preferences).put(put_preferences),
        )
        .route(
            "/v1/me/saved-searches",
            get(list_saved_searches).post(create_saved_search),
        )
        .route(
            "/v1/me/saved-searches/{id}",
            put(update_saved_search).delete(delete_saved_search),
        )
        .layer(DefaultBodyLimit::max(16 * 1024))
        .with_state(state)
}
#[utoipa::path(get,path="/v1/me/onboarding",responses((status=200,body=Onboarding),(status=401),(status=503)),security(("bearerAuth"=[])),tag="Preferences")]
pub async fn get_onboarding(
    AuthenticatedUser(user): AuthenticatedUser,
    State(state): State<PreferencesState>,
) -> Response {
    match state.service.onboarding(user.id).await {
        Ok(v) => response(StatusCode::OK, v),
        Err(e) => error(e),
    }
}
#[utoipa::path(put,path="/v1/me/onboarding",request_body=OnboardingUpdate,responses((status=200,body=Onboarding),(status=422),(status=401),(status=503)),security(("bearerAuth"=[])),tag="Preferences")]
pub async fn put_onboarding(
    AuthenticatedUser(user): AuthenticatedUser,
    State(state): State<PreferencesState>,
    body: Result<Json<OnboardingUpdate>, JsonRejection>,
) -> Response {
    let body = match json(body) {
        Ok(value) => value,
        Err(response) => return response,
    };
    match state
        .service
        .save_onboarding(user.id, body.version, body.status)
        .await
    {
        Ok(v) => response(StatusCode::OK, v),
        Err(e) => error(e),
    }
}
#[utoipa::path(get,path="/v1/me/preferences",responses((status=200,body=Preferences),(status=401),(status=503)),security(("bearerAuth"=[])),tag="Preferences")]
pub async fn get_preferences(
    AuthenticatedUser(user): AuthenticatedUser,
    State(state): State<PreferencesState>,
) -> Response {
    match state.service.preferences(user.id).await {
        Ok(v) => response(StatusCode::OK, v),
        Err(e) => error(e),
    }
}
#[utoipa::path(put,path="/v1/me/preferences",request_body=PreferencesUpdate,responses((status=200,body=Preferences),(status=422),(status=401),(status=503)),security(("bearerAuth"=[])),tag="Preferences")]
pub async fn put_preferences(
    AuthenticatedUser(user): AuthenticatedUser,
    State(state): State<PreferencesState>,
    body: Result<Json<PreferencesUpdate>, JsonRejection>,
) -> Response {
    let body = match json(body) {
        Ok(value) => value,
        Err(response) => return response,
    };
    match state.service.save_preferences(user.id, body.into()).await {
        Ok(v) => response(StatusCode::OK, v),
        Err(e) => error(e),
    }
}

#[utoipa::path(get,path="/v1/me/saved-searches",responses((status=200,body=[SavedSearch]),(status=401),(status=503)),security(("bearerAuth"=[])),tag="Preferences")]
pub async fn list_saved_searches(
    AuthenticatedUser(user): AuthenticatedUser,
    State(state): State<PreferencesState>,
) -> Response {
    match state.service.saved_searches(user.id).await {
        Ok(v) => response(StatusCode::OK, v),
        Err(e) => error(e),
    }
}

#[utoipa::path(post,path="/v1/me/saved-searches",request_body=SavedSearchInput,responses((status=201,body=SavedSearch),(status=401),(status=404),(status=422),(status=503)),security(("bearerAuth"=[])),tag="Preferences")]
pub async fn create_saved_search(
    AuthenticatedUser(user): AuthenticatedUser,
    State(state): State<PreferencesState>,
    body: Result<Json<SavedSearchInput>, JsonRejection>,
) -> Response {
    let body = match json(body) {
        Ok(v) => v,
        Err(r) => return r,
    };
    match state.service.create_saved_search(user.id, body).await {
        Ok(v) => response(StatusCode::CREATED, v),
        Err(e) => error(e),
    }
}

#[utoipa::path(put,path="/v1/me/saved-searches/{id}",request_body=SavedSearchInput,responses((status=200,body=SavedSearch),(status=401),(status=404),(status=422),(status=503)),security(("bearerAuth"=[])),tag="Preferences")]
pub async fn update_saved_search(
    AuthenticatedUser(user): AuthenticatedUser,
    State(state): State<PreferencesState>,
    path: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<SavedSearchInput>, JsonRejection>,
) -> Response {
    let Path(id) = match path {
        Ok(path) => path,
        Err(_) => return error(PreferencesError::Invalid("saved search ID must be a UUID")),
    };
    let body = match json(body) {
        Ok(v) => v,
        Err(r) => return r,
    };
    match state.service.update_saved_search(user.id, id, body).await {
        Ok(v) => response(StatusCode::OK, v),
        Err(e) => error(e),
    }
}

#[utoipa::path(delete,path="/v1/me/saved-searches/{id}",responses((status=204),(status=401),(status=422),(status=503)),security(("bearerAuth"=[])),tag="Preferences")]
pub async fn delete_saved_search(
    AuthenticatedUser(user): AuthenticatedUser,
    State(state): State<PreferencesState>,
    path: Result<Path<Uuid>, PathRejection>,
) -> Response {
    let Path(id) = match path {
        Ok(path) => path,
        Err(_) => return error(PreferencesError::Invalid("saved search ID must be a UUID")),
    };
    match state.service.delete_saved_search(user.id, id).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => error(e),
    }
}
