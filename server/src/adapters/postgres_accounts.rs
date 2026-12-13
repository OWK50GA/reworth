use crate::auth::{Account, AccountStore, AuthError, AuthResult, User};
use async_trait::async_trait;
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

#[derive(Clone)]
pub struct PostgresAccountStore {
    pool: PgPool,
}
impl PostgresAccountStore {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}
#[derive(FromRow)]
struct Row {
    id: Uuid,
    email: String,
    password_hash: String,
    enabled: bool,
}
impl From<Row> for Account {
    fn from(row: Row) -> Self {
        Self {
            user: User {
                id: row.id,
                email: row.email,
            },
            password_hash: row.password_hash,
            enabled: row.enabled,
        }
    }
}
#[async_trait]
impl AccountStore for PostgresAccountStore {
    async fn create(&self, email: String, password_hash: String) -> AuthResult<User> {
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO users (id,email,password_hash) VALUES ($1,$2,$3)")
            .bind(id)
            .bind(&email)
            .bind(password_hash)
            .execute(&self.pool)
            .await
            .map_err(|error| {
                if let sqlx::Error::Database(db) = &error {
                    if db.constraint() == Some("users_email_key") {
                        return AuthError::DuplicateEmail;
                    }
                }
                AuthError::Unavailable
            })?;
        Ok(User { id, email })
    }
    async fn find_email(&self, email: &str) -> AuthResult<Option<Account>> {
        sqlx::query_as::<_, Row>("SELECT id,email,password_hash,enabled FROM users WHERE email=$1")
            .bind(email)
            .fetch_optional(&self.pool)
            .await
            .map(|r| r.map(Into::into))
            .map_err(|_| AuthError::Unavailable)
    }
    async fn find_id(&self, id: Uuid) -> AuthResult<Option<Account>> {
        sqlx::query_as::<_, Row>("SELECT id,email,password_hash,enabled FROM users WHERE id=$1")
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map(|r| r.map(Into::into))
            .map_err(|_| AuthError::Unavailable)
    }
}
