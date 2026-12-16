//! Startup composition and lifecycle; the only production payment implementation
//! constructed here is FiberPaymentRail. No simulated-payment fallback.
use crate::{
    adapters::{
        fiber::{FiberOptions, FiberPaymentRail},
        postgres_trade::PostgresTradeRepository,
    },
    config::Config,
    error::{AppError, HttpResult},
    trade::TradeService,
};
use sqlx::PgPool;
use std::{fs::File, io::Read, path::Path, sync::Arc, time::Duration};
use tokio::{sync::watch, task::JoinSet};

pub struct FiberSecrets {
    key: [u8; 32],
    bearer_token: Option<String>,
}
impl FiberSecrets {
    pub fn load(key_path: &Path, token_path: Option<&Path>) -> HttpResult<Self> {
        let encoded = read_secret(key_path, "FIBER_SETTLEMENT_KEY_FILE")?;
        let mut key = [0; 32];
        if encoded.len() != 64
            || hex::decode_to_slice(&encoded, &mut key).is_err()
            || key == [0; 32]
        {
            return Err(AppError::Config("FIBER_SETTLEMENT_KEY_FILE must contain 64 hex characters encoding a nonzero 32-byte key".into()));
        }
        let bearer_token = token_path
            .map(|path| read_secret(path, "FIBER_AUTH_TOKEN_FILE"))
            .transpose()?;
        if bearer_token.as_ref().is_some_and(|token| {
            reqwest::header::HeaderValue::from_str(&format!("Bearer {token}")).is_err()
        }) {
            return Err(AppError::Config(
                "FIBER_AUTH_TOKEN_FILE must contain a valid single-line token".into(),
            ));
        }
        Ok(Self { key, bearer_token })
    }
}
fn read_secret(path: &Path, setting: &str) -> HttpResult<String> {
    let error = || {
        AppError::Config(format!(
            "{setting} must name a readable, private, nonempty UTF-8 file of at most 4096 bytes"
        ))
    };
    let file = File::open(path).map_err(|_| error())?;
    let metadata = file.metadata().map_err(|_| error())?;
    if !metadata.is_file() {
        return Err(error());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o077 != 0 {
            return Err(error());
        }
    }
    let mut text = String::new();
    file.take(4097)
        .read_to_string(&mut text)
        .map_err(|_| error())?;
    if text.len() > 4096 || text.trim().is_empty() {
        return Err(error());
    }
    Ok(text.trim().to_owned())
}

pub struct RuntimeSettings {
    pub fiber: FiberOptions,
    pub reservation_ttl: Duration,
    pub retry_after: Duration,
    pub poll_interval: Duration,
    pub lease: Duration,
    pub shutdown_timeout: Duration,
    pub concurrency: u8,
    pub guest_max_active_trades: u32,
}
impl RuntimeSettings {
    pub fn from_config(config: &Config) -> HttpResult<Self> {
        let settings = Self {
            fiber: FiberOptions {
                rpc_url: config.fiber_rpc_url.clone(),
                currency: config.fiber_currency.clone(),
                invoice_expiry_seconds: config.fiber_invoice_expiry_seconds,
                final_expiry_delta_ms: config.fiber_final_expiry_delta_ms,
                rpc_timeout: Duration::from_secs(config.fiber_rpc_timeout_seconds),
            },
            reservation_ttl: Duration::from_secs(config.reservation_ttl_seconds),
            retry_after: Duration::from_millis(config.fiber_poll_interval_ms),
            poll_interval: Duration::from_millis(config.outbox_poll_interval_ms),
            lease: Duration::from_secs(config.worker_lease_seconds),
            shutdown_timeout: Duration::from_secs(config.worker_shutdown_timeout_seconds),
            concurrency: config.worker_concurrency,
            guest_max_active_trades: config.guest_max_active_trades,
        };
        settings.validate()?;
        Ok(settings)
    }
    fn validate(&self) -> HttpResult<()> {
        if !(1..=16).contains(&self.concurrency) {
            return Err(AppError::Config(
                "WORKER_CONCURRENCY must be between 1 and 16".into(),
            ));
        }
        for duration in [
            self.reservation_ttl,
            self.retry_after,
            self.poll_interval,
            self.lease,
            self.shutdown_timeout,
            self.fiber.rpc_timeout,
        ] {
            if duration.is_zero() || duration.as_millis() > i64::MAX as u128 {
                return Err(AppError::Config("worker durations and RPC timeout must be positive and fit in signed milliseconds".into()));
            }
        }
        // A settlement attempt can perform three RPCs plus the service's
        // fallback readback. Leave room for database operations as well.
        let minimum = self
            .fiber
            .rpc_timeout
            .checked_mul(4)
            .and_then(|d| d.checked_add(Duration::from_secs(10)))
            .ok_or_else(|| AppError::Config("FIBER_RPC_TIMEOUT_SECONDS is too large".into()))?;
        if self.lease < minimum {
            return Err(AppError::Config(
                "WORKER_LEASE_SECONDS must be at least 4 * FIBER_RPC_TIMEOUT_SECONDS + 10".into(),
            ));
        }
        Ok(())
    }
}

pub struct TradeRuntime {
    pub service: Arc<TradeService>,
    settings: RuntimeSettings,
}
impl TradeRuntime {
    /// Requires migrated storage. Checks persisted key/node bindings but makes
    /// no Fiber RPC or payment mutation during construction.
    pub async fn build(
        pool: PgPool,
        settings: RuntimeSettings,
        secrets: FiberSecrets,
    ) -> HttpResult<Self> {
        settings.validate()?;
        let rail = FiberPaymentRail::new(
            pool.clone(),
            FiberOptions {
                rpc_url: settings.fiber.rpc_url.clone(),
                currency: settings.fiber.currency.clone(),
                invoice_expiry_seconds: settings.fiber.invoice_expiry_seconds,
                final_expiry_delta_ms: settings.fiber.final_expiry_delta_ms,
                rpc_timeout: settings.fiber.rpc_timeout,
            },
            secrets.key,
            secrets.bearer_token,
        )
        .map_err(|_| {
            AppError::Config("invalid Fiber RPC, currency, expiry or secret configuration".into())
        })?;
        rail.verify_persisted_bindings().await.map_err(|_|AppError::Config("could not verify persisted Fiber payment bindings; check database access, settlement key and RPC endpoint (do not replace the key)".into()))?;
        let service = Arc::new(
            TradeService::new(
                Arc::new(PostgresTradeRepository::with_guest_active_limit(
                    pool,
                    settings.guest_max_active_trades,
                )),
                Arc::new(rail),
                settings.reservation_ttl,
                settings.retry_after,
                settings.lease,
            )
            .map_err(|_| AppError::Config("invalid trade service configuration".into()))?,
        );
        Ok(Self { service, settings })
    }
    pub fn start(&self) -> HttpResult<WorkerGroup> {
        WorkerGroup::start(
            self.service.clone(),
            self.settings.concurrency,
            self.settings.poll_interval,
        )
    }
    pub fn shutdown_timeout(&self) -> Duration {
        self.settings.shutdown_timeout
    }
}

pub struct WorkerGroup {
    shutdown: watch::Sender<bool>,
    tasks: JoinSet<crate::ports::PortResult<()>>,
}
impl WorkerGroup {
    pub fn start(service: Arc<TradeService>, concurrency: u8, poll: Duration) -> HttpResult<Self> {
        if !(1..=16).contains(&concurrency) || poll.is_zero() {
            return Err(AppError::Config(
                "invalid worker concurrency or poll interval".into(),
            ));
        }
        let (shutdown, receiver) = watch::channel(false);
        let mut tasks = JoinSet::new();
        for _ in 0..concurrency {
            let service = service.clone();
            let receiver = receiver.clone();
            tasks.spawn(async move { service.run(poll, receiver).await });
        }
        Ok(Self { shutdown, tasks })
    }
    pub fn subscribe(&self) -> watch::Receiver<bool> {
        self.shutdown.subscribe()
    }
    pub fn signal_shutdown(&self) {
        self.shutdown.send_replace(true);
    }
    /// Any exit before coordinated shutdown is unexpected, including a panic.
    pub async fn wait_for_exit(&mut self) -> AppError {
        let _ = self.tasks.join_next().await;
        AppError::InternalServerError("trade worker exited unexpectedly".into())
    }
    pub async fn shutdown(mut self, deadline: Duration) -> HttpResult<()> {
        self.signal_shutdown();
        let drain = async {
            let mut failed = false;
            while let Some(result) = self.tasks.join_next().await {
                if !matches!(result, Ok(Ok(()))) {
                    failed = true;
                }
            }
            if failed {
                Err(AppError::InternalServerError(
                    "trade worker failed during shutdown".into(),
                ))
            } else {
                Ok(())
            }
        };
        match tokio::time::timeout(deadline, drain).await {
            Ok(result) => result,
            Err(_) => {
                self.tasks.abort_all();
                while self.tasks.join_next().await.is_some() {}
                Err(AppError::InternalServerError("trade worker shutdown deadline exceeded; unfinished work remains recoverable after lease expiry".into()))
            }
        }
    }
}

#[cfg(test)]
#[path = "runtime_tests.rs"]
mod tests;
