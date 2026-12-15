use crate::{
    auth::{AuthError, AuthService, User},
    guest::{GuestError, GuestSession, GuestSessionService},
};
use axum::{
    extract::{FromRef, FromRequestParts},
    http::{StatusCode, header, request::Parts},
    response::{IntoResponse, Response},
};
use serde_json::json;
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuyerPrincipal {
    Account(User),
    Guest(GuestSession),
}
impl BuyerPrincipal {
    pub fn id(&self) -> uuid::Uuid {
        match self {
            Self::Account(user) => user.id,
            Self::Guest(session) => session.id,
        }
    }
    pub fn is_guest(&self) -> bool {
        matches!(self, Self::Guest(_))
    }
}

#[derive(Debug, thiserror::Error)]
pub enum PrincipalError {
    #[error("authentication required")]
    Missing,
    #[error("account and guest credentials cannot be used together")]
    ConflictingCredentials,
    #[error("invalid account access token")]
    Account(#[from] AuthError),
    #[error("invalid or expired guest session")]
    Guest(#[from] GuestError),
}
pub struct PrincipalRejection(pub PrincipalError);
impl IntoResponse for PrincipalRejection {
    fn into_response(self) -> Response {
        let (status, message) = match self.0 {
            PrincipalError::Missing => (
                StatusCode::UNAUTHORIZED,
                "authentication or guest session required",
            ),
            PrincipalError::ConflictingCredentials => (
                StatusCode::BAD_REQUEST,
                "use either account or guest credentials, not both",
            ),
            PrincipalError::Account(AuthError::Busy) => (
                StatusCode::TOO_MANY_REQUESTS,
                "authentication service busy; retry later",
            ),
            PrincipalError::Account(_) => {
                (StatusCode::UNAUTHORIZED, "invalid or expired access token")
            }
            PrincipalError::Guest(GuestError::Unavailable) => (
                StatusCode::SERVICE_UNAVAILABLE,
                "guest session service unavailable; retry later",
            ),
            PrincipalError::Guest(GuestError::Invalid) => {
                (StatusCode::UNAUTHORIZED, "invalid or expired guest session")
            }
            PrincipalError::Guest(_) => {
                (StatusCode::UNAUTHORIZED, "invalid or expired guest session")
            }
        };
        let mut response = (
            status,
            axum::Json(json!({"message":message,"status":status.as_u16().to_string()})),
        )
            .into_response();
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
        response
    }
}

impl<S> FromRequestParts<S> for BuyerPrincipal
where
    S: Send + Sync,
    Arc<AuthService>: FromRef<S>,
    Arc<GuestSessionService>: FromRef<S>,
{
    type Rejection = PrincipalRejection;
    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let authorization = parts.headers.get_all(header::AUTHORIZATION).iter().count();
        let guest = parts.headers.get_all("x-guest-session").iter().count();
        if authorization > 1 || guest > 1 {
            return Err(PrincipalRejection(PrincipalError::ConflictingCredentials));
        }
        if authorization == 1 && guest == 1 {
            return Err(PrincipalRejection(PrincipalError::ConflictingCredentials));
        }
        if authorization == 1 {
            let value = parts
                .headers
                .get(header::AUTHORIZATION)
                .and_then(|v| v.to_str().ok())
                .ok_or(PrincipalRejection(PrincipalError::Account(
                    AuthError::InvalidToken,
                )))?;
            let mut pieces = value.split_ascii_whitespace();
            let scheme = pieces
                .next()
                .ok_or(PrincipalRejection(PrincipalError::Account(
                    AuthError::InvalidToken,
                )))?;
            let token = pieces
                .next()
                .ok_or(PrincipalRejection(PrincipalError::Account(
                    AuthError::InvalidToken,
                )))?;
            if !scheme.eq_ignore_ascii_case("bearer") || pieces.next().is_some() {
                return Err(PrincipalRejection(PrincipalError::Account(
                    AuthError::InvalidToken,
                )));
            }
            return Arc::<AuthService>::from_ref(state)
                .authenticate(token)
                .await
                .map(BuyerPrincipal::Account)
                .map_err(|error| PrincipalRejection(PrincipalError::Account(error)));
        }
        if guest == 1 {
            let secret = parts
                .headers
                .get("x-guest-session")
                .and_then(|v| v.to_str().ok())
                .ok_or(PrincipalRejection(PrincipalError::Guest(
                    GuestError::Invalid,
                )))?;
            return Arc::<GuestSessionService>::from_ref(state)
                .resolve(secret)
                .await
                .map(|session| BuyerPrincipal::Guest(session))
                .map_err(|error| PrincipalRejection(PrincipalError::Guest(error)));
        }
        Err(PrincipalRejection(PrincipalError::Missing))
    }
}
