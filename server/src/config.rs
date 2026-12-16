use std::{env, fmt, net::IpAddr, str::FromStr};

use redis::{IntoConnectionInfo, RedisConnectionInfo};
use sqlx::postgres::{PgConnectOptions, PgSslMode};

use crate::error::{AppError, HttpResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeEnv {
    Production,
    Development,
    Staging,
}

impl NodeEnv {
    fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "production" => Some(Self::Production),
            "development" => Some(Self::Development),
            "staging" => Some(Self::Staging),
            _ => None,
        }
    }

    pub fn is_production(self) -> bool {
        matches!(self, Self::Production)
    }
}

#[derive(Clone)]
pub struct Config {
    pub node_env: NodeEnv,
    pub port: u16,
    pub db_host: String,
    pub db_port: u16,
    pub db_user: String,
    pub db_password: String,
    pub db_name: String,
    pub db_ssl: bool,
    pub db_ca_cert_file: Option<String>,
    pub redis_host: String,
    pub redis_port: u16,
    pub redis_password: Option<String>,
    pub redis_tls: bool,
    pub trust_proxy_headers: bool,
    pub trusted_proxy_ips: Vec<IpAddr>,
    pub redis_default_ttl: u64,
    pub rate_limit_window_seconds: u64,
    pub guest_session_rate_limit: u64,
    pub guest_trade_rate_limit: u64,
    pub guest_trade_ip_rate_limit: u64,
    pub guest_poll_rate_limit: u64,
    pub guest_poll_ip_rate_limit: u64,
    pub guest_cancel_rate_limit: u64,
    pub guest_cancel_ip_rate_limit: u64,
    pub notification_rate_limit: u64,
    pub notification_ip_rate_limit: u64,
    pub guest_max_active_trades: u32,
    pub jwt_access_secret: String,

    pub fiber_rpc_url: String,
    pub fiber_settlement_key_file: String,
    pub fiber_auth_token_file: Option<String>,
    pub fiber_rpc_timeout_seconds: u64,
    pub worker_lease_seconds: u64,
    pub worker_shutdown_timeout_seconds: u64,
    pub fiber_currency: String,
    pub fiber_invoice_expiry_seconds: u64,
    pub fiber_final_expiry_delta_ms: u64,
    pub fiber_payment_timeout_seconds: u64,
    pub fiber_poll_interval_ms: u64,

    pub reservation_ttl_seconds: u64,
    pub worker_concurrency: u8,
    pub outbox_poll_interval_ms: u64,

    pub app_version: String,
    pub cors_origin: String,
    pub media_public_base_url: Option<String>,
}

impl fmt::Debug for Config {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Config")
            .field("node_env", &self.node_env)
            .field("port", &self.port)
            .field("db_host", &self.db_host)
            .field("db_port", &self.db_port)
            .field("db_user", &self.db_user)
            .field("db_password", &"[REDACTED]")
            .field("db_name", &self.db_name)
            .field("db_ssl", &self.db_ssl)
            .field(
                "db_ca_cert_file",
                &self.db_ca_cert_file.as_ref().map(|_| "[CONFIGURED]"),
            )
            .field("redis_host", &self.redis_host)
            .field("redis_port", &self.redis_port)
            .field(
                "redis_password",
                &self.redis_password.as_ref().map(|_| "[REDACTED]"),
            )
            .field("redis_tls", &self.redis_tls)
            .field("trust_proxy_headers", &self.trust_proxy_headers)
            .field("trusted_proxy_ips", &self.trusted_proxy_ips)
            .field("redis_default_ttl", &self.redis_default_ttl)
            .field("rate_limit_window_seconds", &self.rate_limit_window_seconds)
            .field("guest_session_rate_limit", &self.guest_session_rate_limit)
            .field("guest_trade_rate_limit", &self.guest_trade_rate_limit)
            .field("guest_trade_ip_rate_limit", &self.guest_trade_ip_rate_limit)
            .field("guest_poll_rate_limit", &self.guest_poll_rate_limit)
            .field("guest_poll_ip_rate_limit", &self.guest_poll_ip_rate_limit)
            .field("guest_cancel_rate_limit", &self.guest_cancel_rate_limit)
            .field(
                "guest_cancel_ip_rate_limit",
                &self.guest_cancel_ip_rate_limit,
            )
            .field("notification_rate_limit", &self.notification_rate_limit)
            .field(
                "notification_ip_rate_limit",
                &self.notification_ip_rate_limit,
            )
            .field("guest_max_active_trades", &self.guest_max_active_trades)
            .field("jwt_access_secret", &"[REDACTED]")
            .field("fiber_rpc_url", &self.fiber_rpc_url)
            .field("fiber_rpc_timeout_seconds", &self.fiber_rpc_timeout_seconds)
            .field("worker_lease_seconds", &self.worker_lease_seconds)
            .field(
                "worker_shutdown_timeout_seconds",
                &self.worker_shutdown_timeout_seconds,
            )
            .field("fiber_currency", &self.fiber_currency)
            .field("fiber_poll_interval_ms", &self.fiber_poll_interval_ms)
            .field(
                "fiber_invoice_expiry_seconds",
                &self.fiber_invoice_expiry_seconds,
            )
            .field(
                "fiber_payment_timeout_seconds",
                &self.fiber_payment_timeout_seconds,
            )
            .field(
                "fiber_final_expiry_delta_ms",
                &self.fiber_final_expiry_delta_ms,
            )
            .field("reservation_ttl_seconds", &self.reservation_ttl_seconds)
            .field("worker_concurrency", &self.worker_concurrency)
            .field("outbox_poll_interval_ms", &self.outbox_poll_interval_ms)
            .field("app_version", &self.app_version)
            .field("cors_origin", &self.cors_origin)
            .field("media_public_base_url", &self.media_public_base_url)
            .finish()
    }
}

impl Config {
    pub fn from_env() -> HttpResult<Self> {
        dotenvy::dotenv().ok();

        let node_env = env::var("NODE_ENV")
            .ok()
            .and_then(|v| NodeEnv::parse(&v))
            .unwrap_or(NodeEnv::Development);

        let port = optional_parse("PORT", 3000)?;
        let db_host = required("DATABASE_HOST")?;
        let db_port = optional_parse("DATABASE_PORT", 5432)?;
        let db_user = required("DATABASE_USER")?;
        let db_password = required("DATABASE_PASSWORD")?;
        let db_name = required("DATABASE_NAME")?;
        let db_ssl = optional_parse("DATABASE_SSL", false)?;
        let db_ca_cert_file = optional("DATABASE_CA_CERT_FILE");

        let redis_host = required("REDIS_HOST")?;
        let redis_port = optional_parse("REDIS_PORT", 6379)?;
        let redis_password = optional("REDIS_PASSWORD");
        let redis_tls = optional_parse("REDIS_TLS", false)?;
        let trust_proxy_headers = optional_parse("TRUST_PROXY_HEADERS", false)?;
        let trusted_proxy_ips = parse_trusted_proxy_ips()?;
        if trust_proxy_headers && trusted_proxy_ips.is_empty() {
            return Err(AppError::Config(
                "TRUSTED_PROXY_IPS is required when TRUST_PROXY_HEADERS=true".to_string(),
            ));
        }
        let redis_default_ttl = optional_parse("REDIS_DEFAULT_TTL", 900_u64)?;
        let rate_limit_window_seconds = optional_parse("RATE_LIMIT_WINDOW_SECONDS", 60_u64)?;
        let guest_session_rate_limit = optional_parse("GUEST_SESSION_RATE_LIMIT", 5_u64)?;
        let guest_trade_rate_limit = optional_parse("GUEST_TRADE_RATE_LIMIT", 5_u64)?;
        let guest_trade_ip_rate_limit = optional_parse("GUEST_TRADE_IP_RATE_LIMIT", 20_u64)?;
        let guest_poll_rate_limit = optional_parse("GUEST_POLL_RATE_LIMIT", 60_u64)?;
        let guest_poll_ip_rate_limit = optional_parse("GUEST_POLL_IP_RATE_LIMIT", 120_u64)?;
        let guest_cancel_rate_limit = optional_parse("GUEST_CANCEL_RATE_LIMIT", 10_u64)?;
        let guest_cancel_ip_rate_limit = optional_parse("GUEST_CANCEL_IP_RATE_LIMIT", 30_u64)?;
        let notification_rate_limit = optional_parse("NOTIFICATION_RATE_LIMIT", 30_u64)?;
        let notification_ip_rate_limit = optional_parse("NOTIFICATION_IP_RATE_LIMIT", 60_u64)?;
        let guest_max_active_trades = optional_parse("GUEST_MAX_ACTIVE_TRADES", 3_u32)?;
        if rate_limit_window_seconds == 0
            || guest_session_rate_limit == 0
            || guest_trade_rate_limit == 0
            || guest_trade_ip_rate_limit == 0
            || guest_poll_rate_limit == 0
            || guest_poll_ip_rate_limit == 0
            || guest_cancel_rate_limit == 0
            || guest_cancel_ip_rate_limit == 0
            || notification_rate_limit == 0
            || notification_ip_rate_limit == 0
            || guest_max_active_trades == 0
        {
            return Err(AppError::Config(
                "rate limits and GUEST_MAX_ACTIVE_TRADES must be positive".into(),
            ));
        }

        let jwt_access_secret = required("JWT_ACCESS_SECRET")?;
        if jwt_access_secret.len() < 32 {
            return Err(AppError::Config(
                "JWT_ACCESS_SECRET must contain at least 32 bytes".into(),
            ));
        }

        let fiber_settlement_key_file = optional_parse(
            "FIBER_SETTLEMENT_KEY_FILE",
            ".secrets/fiber_settlement_key".to_string(),
        )?;
        let fiber_auth_token_file = optional("FIBER_AUTH_TOKEN_FILE");
        let fiber_rpc_timeout_seconds = optional_parse("FIBER_RPC_TIMEOUT_SECONDS", 10)?;
        let worker_lease_seconds = optional_parse("WORKER_LEASE_SECONDS", 60)?;
        let worker_shutdown_timeout_seconds =
            optional_parse("WORKER_SHUTDOWN_TIMEOUT_SECONDS", 60)?;
        let fiber_rpc_url = optional_parse("FIBER_RPC_URL", "http://127.0.0.1:8227".to_string())?;
        let fiber_currency = optional_parse("FIBER_CURRENCY", "Fibt".to_string())?;
        let fiber_invoice_expiry_seconds = optional_parse("FIBER_INVOICE_EXPIRY_SECONDS", 600)?;
        let fiber_final_expiry_delta_ms = optional_parse("FIBER_FINAL_EXPIRY_DELTA_MS", 57600000)?;
        let fiber_payment_timeout_seconds = optional_parse("FIBER_PAYMENT_TIMEOUT_SECONDS", 60)?;
        let fiber_poll_interval_ms = optional_parse("FIBER_POLL_INTERVAL_MS", 1000)?;

        let reservation_ttl_seconds = optional_parse("RESERVATION_TTL_SECONDS", 900)?;
        let worker_concurrency = optional_parse("WORKER_CONCURRENCY", 4)?;
        let outbox_poll_interval_ms = optional_parse("OUTBOX_POLL_INTERVAL_MS", 1000)?;

        let app_version = env!("CARGO_PKG_VERSION").to_string();
        let cors_origin = optional_parse("CORS_ORIGIN", "*".to_string())?;
        let media_public_base_url = optional("MEDIA_PUBLIC_BASE_URL");

        Ok(Self {
            node_env,
            port,
            db_host,
            db_port,
            db_user,
            db_password,
            db_name,
            db_ssl,
            db_ca_cert_file,
            redis_host,
            redis_port,
            redis_password,
            redis_tls,
            trust_proxy_headers,
            trusted_proxy_ips,
            redis_default_ttl,
            rate_limit_window_seconds,
            guest_session_rate_limit,
            guest_trade_rate_limit,
            guest_trade_ip_rate_limit,
            guest_poll_rate_limit,
            guest_poll_ip_rate_limit,
            guest_cancel_rate_limit,
            guest_cancel_ip_rate_limit,
            notification_rate_limit,
            notification_ip_rate_limit,
            guest_max_active_trades,
            jwt_access_secret,
            fiber_rpc_url,
            fiber_settlement_key_file,
            fiber_auth_token_file,
            fiber_rpc_timeout_seconds,
            worker_lease_seconds,
            worker_shutdown_timeout_seconds,
            fiber_currency,
            fiber_invoice_expiry_seconds,
            fiber_final_expiry_delta_ms,
            fiber_payment_timeout_seconds,
            fiber_poll_interval_ms,
            reservation_ttl_seconds,
            worker_concurrency,
            outbox_poll_interval_ms,
            app_version,
            cors_origin,
            media_public_base_url,
        })
    }

    pub fn postgres_url(&self) -> String {
        let sslmode = if self.db_ssl {
            "verify-full"
        } else {
            "disable"
        };
        format!(
            "postgres://{}:{}@{}:{}/{}?sslmode={sslmode}",
            self.db_user, self.db_password, self.db_host, self.db_port, self.db_name
        )
    }

    pub fn postgres_connection_options(&self) -> HttpResult<PgConnectOptions> {
        let ssl_mode = if self.db_ssl {
            PgSslMode::VerifyFull
        } else {
            PgSslMode::Allow
        };
        let mut options = PgConnectOptions::new()
            .host(&self.db_host)
            .port(self.db_port)
            .username(&self.db_user)
            .password(&self.db_password)
            .database(&self.db_name)
            .ssl_mode(ssl_mode);
        if let Some(ca_cert_file) = &self.db_ca_cert_file {
            options = options.ssl_root_cert(ca_cert_file);
        }
        Ok(options)
    }

    pub fn redis_connection_info(&self) -> HttpResult<redis::ConnectionInfo> {
        let address = if self.redis_tls {
            redis::ConnectionAddr::TcpTls {
                host: self.redis_host.clone(),
                port: self.redis_port,
                insecure: false,
                tls_params: None,
            }
        } else {
            redis::ConnectionAddr::Tcp(self.redis_host.clone(), self.redis_port)
        };

        let mut settings = RedisConnectionInfo::default();

        if let Some(password) = &self.redis_password {
            settings = settings.set_password(password);
        }

        let info = address
            .into_connection_info()
            .map_err(|err| AppError::Config(err.to_string()))?
            .set_redis_settings(settings);

        Ok(info)
    }
}

fn required(name: &str) -> HttpResult<String> {
    optional(name).ok_or_else(|| AppError::Config(format!("{name} is required")))
}

fn optional(name: &str) -> Option<String> {
    env::var(name).ok().filter(|value| !value.trim().is_empty())
}

fn parse_trusted_proxy_ips() -> Result<Vec<IpAddr>, AppError> {
    let Some(value) = optional("TRUSTED_PROXY_IPS") else {
        return Ok(Vec::new());
    };

    value
        .split(',')
        .map(str::trim)
        .map(|value| {
            value.parse::<IpAddr>().map_err(|error| {
                AppError::Config(format!(
                    "TRUSTED_PROXY_IPS has invalid IP '{value}': {error}"
                ))
            })
        })
        .collect()
}

fn optional_parse<T>(name: &str, default: T) -> HttpResult<T>
where
    T: FromStr,
    T::Err: fmt::Display,
{
    match env::var(name) {
        Ok(value) if value.trim().is_empty() => {
            Err(AppError::Config(format!("{name} cannot be empty")))
        }
        Ok(value) => value
            .parse::<T>()
            .map_err(|err| AppError::Config(format!("{name} has invalid value '{value}': {err}"))),
        Err(env::VarError::NotPresent) => Ok(default),
        Err(err) => Err(AppError::Config(format!("{name} could not be read: {err}"))),
    }
}

fn _required_url(name: &str) -> HttpResult<String> {
    let value = required(name)?;
    reqwest::Url::parse(&value)
        .map(|_| value.clone())
        .map_err(|err| AppError::Config(format!("{name} must be a valid URL: {err}")))
}

fn _optional_url(name: &str) -> HttpResult<Option<String>> {
    let Some(value) = optional(name) else {
        return Ok(None);
    };
    reqwest::Url::parse(&value)
        .map(|_| Some(value.clone()))
        .map_err(|err| AppError::Config(format!("{name} must be a valid URL: {err}")))
}
