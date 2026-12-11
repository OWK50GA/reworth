use crate::{
    auth::{AuthError, AuthService, Session, User},
    error::AppError,
};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, FromRef, FromRequestParts, State, rejection::JsonRejection},
    http::{StatusCode, header, request::Parts},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::Deserialize;
use std::sync::Arc;

#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Credentials {
    pub email: String,
    #[schema(format = Password)]
    pub password: String,
}

pub struct AuthRejection(pub AuthError);
impl From<AuthError> for AuthRejection {
    fn from(error: AuthError) -> Self {
        Self(error)
    }
}
impl IntoResponse for AuthRejection {
    fn into_response(self) -> Response {
        let (status, message) = match self.0 {
            AuthError::InvalidInput(message) => (StatusCode::UNPROCESSABLE_ENTITY, message),
            AuthError::DuplicateEmail => (
                StatusCode::CONFLICT,
                "an account with this email already exists",
            ),
            AuthError::InvalidCredentials => {
                (StatusCode::UNAUTHORIZED, "invalid email or password")
            }
            AuthError::InvalidToken => {
                (StatusCode::UNAUTHORIZED, "invalid or expired access token")
            }
            AuthError::Busy => (
                StatusCode::TOO_MANY_REQUESTS,
                "authentication service busy; retry later",
            ),
            _ => (
                StatusCode::SERVICE_UNAVAILABLE,
                "authentication service unavailable",
            ),
        };
        let mut response = (
            status,
            Json(serde_json::json!({"message":message,"status":status.as_u16().to_string()})),
        )
            .into_response();
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
        if status == StatusCode::UNAUTHORIZED {
            response
                .headers_mut()
                .insert(header::WWW_AUTHENTICATE, "Bearer".parse().unwrap());
        }
        if status == StatusCode::TOO_MANY_REQUESTS {
            response
                .headers_mut()
                .insert(header::RETRY_AFTER, "1".parse().unwrap());
        }
        response
    }
}

/// Extract identity from a validated token and an enabled database account.
/// Future handlers use this identity instead of user IDs supplied in JSON.
pub struct AuthenticatedUser(pub User);
impl<S> FromRequestParts<S> for AuthenticatedUser
where
    S: Send + Sync,
    Arc<AuthService>: FromRef<S>,
{
    type Rejection = AuthRejection;
    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let invalid = || AuthRejection(AuthError::InvalidToken);
        if parts.headers.get_all(header::AUTHORIZATION).iter().count() != 1 {
            return Err(invalid());
        }
        let value = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .ok_or_else(invalid)?;
        let mut pieces = value.split_ascii_whitespace();
        let scheme = pieces.next().ok_or_else(invalid)?;
        let token = pieces.next().ok_or_else(invalid)?;
        if !scheme.eq_ignore_ascii_case("bearer") || pieces.next().is_some() {
            return Err(invalid());
        }
        Ok(Self(
            Arc::<AuthService>::from_ref(state)
                .authenticate(token)
                .await?,
        ))
    }
}

pub fn router<S>(service: Arc<AuthService>) -> Router<S> {
    Router::new()
        .route("/v1/auth/register", post(register))
        .route("/v1/auth/login", post(login))
        .route("/v1/me", get(me))
        .layer(DefaultBodyLimit::max(8192))
        .with_state(service)
}

fn input(input: Result<Json<Credentials>, JsonRejection>) -> Result<Credentials, AppError> {
    input.map(|Json(value)| value).map_err(|_| {
        AppError::BadRequest("expected an email and password JSON object within 8 KiB".into())
    })
}
fn session_response(status: StatusCode, session: Session) -> Response {
    (status, [(header::CACHE_CONTROL, "no-store")], Json(session)).into_response()
}

#[utoipa::path(post,path="/v1/auth/register",request_body=Credentials,responses((status=201,description="Account created",body=Session),(status=400,description="Invalid JSON"),(status=409,description="Email already registered"),(status=422,description="Invalid email or password"),(status=429,description="Too many requests"),(status=503,description="Authentication unavailable")),tag="Accounts")]
pub async fn register(
    State(service): State<Arc<AuthService>>,
    body: Result<Json<Credentials>, JsonRejection>,
) -> Response {
    let credentials = match input(body) {
        Ok(value) => value,
        Err(error) => return error.into_response(),
    };
    match service
        .register(credentials.email, credentials.password)
        .await
    {
        Ok(session) => session_response(StatusCode::CREATED, session),
        Err(error) => AuthRejection(error).into_response(),
    }
}
#[utoipa::path(post,path="/v1/auth/login",request_body=Credentials,responses((status=200,description="Authenticated",body=Session),(status=400,description="Invalid JSON"),(status=401,description="Invalid credentials"),(status=429,description="Too many requests"),(status=503,description="Authentication unavailable")),tag="Accounts")]
pub async fn login(
    State(service): State<Arc<AuthService>>,
    body: Result<Json<Credentials>, JsonRejection>,
) -> Response {
    let credentials = match input(body) {
        Ok(value) => value,
        Err(error) => return error.into_response(),
    };
    match service.login(credentials.email, credentials.password).await {
        Ok(session) => session_response(StatusCode::OK, session),
        Err(error) => AuthRejection(error).into_response(),
    }
}
#[utoipa::path(get,path="/v1/me",responses((status=200,description="Authenticated account",body=User),(status=401,description="Missing, invalid or expired token"),(status=503,description="Authentication unavailable")),security(("bearerAuth"=[])),tag="Accounts")]
pub async fn me(AuthenticatedUser(user): AuthenticatedUser) -> impl IntoResponse {
    ([(header::CACHE_CONTROL, "no-store")], Json(user))
}
