//! Account/application contracts. Secrets have no Debug/Serialize implementation.
use argon2::{
    Argon2, PasswordHash, PasswordHasher, PasswordVerifier,
    password_hash::{SaltString, rand_core::OsRng},
};
use async_trait::async_trait;
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio::sync::Semaphore;
use uuid::Uuid;

pub const ACCESS_TOKEN_SECONDS: u64 = 900;
const ISSUER: &str = "reworth";
const AUDIENCE: &str = "reworth-api";

#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    #[error("{0}")]
    InvalidInput(&'static str),
    #[error("an account with this email already exists")]
    DuplicateEmail,
    #[error("invalid email or password")]
    InvalidCredentials,
    #[error("invalid or expired access token")]
    InvalidToken,
    #[error("authentication service unavailable")]
    Unavailable,
    #[error("authentication service busy; retry later")]
    Busy,
    #[error("JWT_ACCESS_SECRET must contain at least 32 bytes")]
    InvalidConfiguration,
}
pub type AuthResult<T> = Result<T, AuthError>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct User {
    pub id: Uuid,
    pub email: String,
}

pub struct Account {
    pub user: User,
    pub password_hash: String,
    pub enabled: bool,
}

#[async_trait]
pub trait AccountStore: Send + Sync {
    async fn create(&self, email: String, password_hash: String) -> AuthResult<User>;
    async fn find_email(&self, email: &str) -> AuthResult<Option<Account>>;
    async fn find_id(&self, id: Uuid) -> AuthResult<Option<Account>>;
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Session {
    pub user: User,
    pub access_token: String,
    pub token_type: &'static str,
    pub expires_in: u64,
}

#[derive(Serialize, Deserialize)]
struct Claims {
    sub: Uuid,
    iss: String,
    aud: String,
    iat: u64,
    nbf: u64,
    exp: u64,
    token_use: String,
}

pub struct AuthService {
    store: Arc<dyn AccountStore>,
    encoding: EncodingKey,
    decoding: DecodingKey,
    hash_slots: Arc<Semaphore>,
}

fn email(value: &str) -> AuthResult<String> {
    let value = value.trim().to_ascii_lowercase();
    let invalid = || AuthError::InvalidInput("provide a valid email address");
    if !value.is_ascii() || value.len() > 254 {
        return Err(invalid());
    }
    let (local, domain) = value.split_once('@').ok_or_else(invalid)?;
    if local.is_empty()
        || local.len() > 64
        || local.starts_with('.')
        || local.ends_with('.')
        || local.contains("..")
        || !local
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b".!#$%&'*+-/=?^_`{|}~".contains(&c))
        || !domain.contains('.')
        || domain.split('.').any(|label| {
            label.is_empty()
                || label.len() > 63
                || label.starts_with('-')
                || label.ends_with('-')
                || !label
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
    {
        return Err(invalid());
    }
    Ok(value)
}

fn password(value: &str) -> AuthResult<()> {
    if value.chars().count() < 12 || value.len() > 128 {
        return Err(AuthError::InvalidInput(
            "password must have at least 12 characters and at most 128 bytes",
        ));
    }
    Ok(())
}

fn hash(value: &str) -> AuthResult<String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(value.as_bytes(), &salt)
        .map(|v| v.to_string())
        .map_err(|_| AuthError::Unavailable)
}

impl AuthService {
    pub fn new(store: Arc<dyn AccountStore>, secret: &[u8]) -> AuthResult<Self> {
        if secret.len() < 32 {
            return Err(AuthError::InvalidConfiguration);
        }
        Ok(Self {
            store,
            encoding: EncodingKey::from_secret(secret),
            decoding: DecodingKey::from_secret(secret),
            hash_slots: Arc::new(Semaphore::new(4)),
        })
    }
    pub async fn register(&self, address: String, secret: String) -> AuthResult<Session> {
        let address = email(&address)?;
        password(&secret)?;
        let permit = self
            .hash_slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| AuthError::Busy)?;
        let password_hash = tokio::task::spawn_blocking(move || {
            let _permit = permit;
            hash(&secret)
        })
        .await
        .map_err(|_| AuthError::Unavailable)??;
        let user = self.store.create(address, password_hash).await?;
        self.session(user)
    }
    pub async fn login(&self, address: String, secret: String) -> AuthResult<Session> {
        let address = email(&address).map_err(|_| AuthError::InvalidCredentials)?;
        password(&secret).map_err(|_| AuthError::InvalidCredentials)?;
        let account = self.store.find_email(&address).await?;
        let permit = self
            .hash_slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| AuthError::Busy)?;
        let user = tokio::task::spawn_blocking(move || {
            let _permit = permit;
            match account {
                Some(account) => {
                    let parsed = PasswordHash::new(&account.password_hash)
                        .map_err(|_| AuthError::Unavailable)?;
                    let verified = Argon2::default()
                        .verify_password(secret.as_bytes(), &parsed)
                        .is_ok();
                    if verified && account.enabled {
                        Ok(account.user)
                    } else {
                        Err(AuthError::InvalidCredentials)
                    }
                }
                None => {
                    // Comparable password work for an unknown email; no quick
                    // database-miss path that skips the expensive password hash.
                    hash(&secret)?;
                    Err(AuthError::InvalidCredentials)
                }
            }
        })
        .await
        .map_err(|_| AuthError::Unavailable)??;
        self.session(user)
    }
    fn session(&self, user: User) -> AuthResult<Session> {
        let now = jsonwebtoken::get_current_timestamp();
        let claims = Claims {
            sub: user.id,
            iss: ISSUER.into(),
            aud: AUDIENCE.into(),
            iat: now,
            nbf: now,
            exp: now + ACCESS_TOKEN_SECONDS,
            token_use: "access".into(),
        };
        let access_token =
            jsonwebtoken::encode(&Header::new(Algorithm::HS256), &claims, &self.encoding)
                .map_err(|_| AuthError::Unavailable)?;
        Ok(Session {
            user,
            access_token,
            token_type: "Bearer",
            expires_in: ACCESS_TOKEN_SECONDS,
        })
    }
    pub async fn authenticate(&self, token: &str) -> AuthResult<User> {
        if token.len() > 4096 {
            return Err(AuthError::InvalidToken);
        }
        let mut validation = Validation::new(Algorithm::HS256);
        validation.leeway = 0;
        validation.validate_nbf = true;
        validation.set_audience(&[AUDIENCE]);
        validation.set_issuer(&[ISSUER]);
        validation.set_required_spec_claims(&["sub", "exp", "iat", "nbf", "iss", "aud"]);
        let claims = jsonwebtoken::decode::<Claims>(token, &self.decoding, &validation)
            .map_err(|_| AuthError::InvalidToken)?
            .claims;
        let now = jsonwebtoken::get_current_timestamp();
        if claims.token_use != "access"
            || claims.iat > now
            || claims.nbf > now
            || claims.exp <= now
            || claims.exp <= claims.iat
            || claims.exp - claims.iat > ACCESS_TOKEN_SECONDS
        {
            return Err(AuthError::InvalidToken);
        }
        let account = self
            .store
            .find_id(claims.sub)
            .await?
            .filter(|a| a.enabled)
            .ok_or(AuthError::InvalidToken)?;
        Ok(account.user)
    }
}
