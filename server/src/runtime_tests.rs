use super::*;
use crate::{domain::TradeId, ports::*, trade::*};
use async_trait::async_trait;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use tokio::sync::Notify;
use uuid::Uuid;

struct SecretFile(std::path::PathBuf);
impl SecretFile {
    fn new(contents: &str) -> Self {
        let path = std::env::temp_dir().join(format!("reworth-secret-test-{}", Uuid::new_v4()));
        let mut options = std::fs::OpenOptions::new();
        options.create_new(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        use std::io::Write;
        options
            .open(&path)
            .unwrap()
            .write_all(contents.as_bytes())
            .unwrap();
        Self(path)
    }
}
impl Drop for SecretFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[test]
fn secret_loading_is_stable_and_errors_do_not_expose_contents() {
    let encoded = "ab".repeat(32);
    let key = SecretFile::new(&format!("{encoded}\n"));
    let token = SecretFile::new("private-test-token\n");
    let a = FiberSecrets::load(&key.0, Some(&token.0)).unwrap();
    let b = FiberSecrets::load(&key.0, None).unwrap();
    assert_eq!(a.key, b.key);
    assert_eq!(a.key, [0xab; 32]);
    assert_eq!(a.bearer_token.as_deref(), Some("private-test-token"));
    for bad in [
        "secret-that-must-not-be-logged".to_owned(),
        "00".repeat(32),
        "a".repeat(65),
        "x".repeat(4097),
    ] {
        let file = SecretFile::new(&bad);
        let error = FiberSecrets::load(&file.0, None).err().unwrap().to_string();
        assert!(!error.contains(&bad));
    }
    let invalid_token = SecretFile::new("private\ninvalid");
    assert!(FiberSecrets::load(&key.0, Some(&invalid_token.0)).is_err());
    let missing = key.0.with_extension("missing");
    assert!(FiberSecrets::load(&missing, None).is_err());
    assert!(!missing.exists()); // no generated fallback key
}

#[cfg(unix)]
#[test]
fn world_readable_key_is_rejected() {
    use std::os::unix::fs::PermissionsExt;
    let key = SecretFile::new(&"ab".repeat(32));
    std::fs::set_permissions(&key.0, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert!(FiberSecrets::load(&key.0, None).is_err());
}

fn settings() -> RuntimeSettings {
    RuntimeSettings {
        fiber: FiberOptions {
            rpc_url: "http://127.0.0.1:8227".into(),
            currency: "Fibt".into(),
            invoice_expiry_seconds: 600,
            final_expiry_delta_ms: 57_600_000,
            rpc_timeout: Duration::from_secs(10),
        },
        reservation_ttl: Duration::from_secs(300),
        retry_after: Duration::from_secs(1),
        poll_interval: Duration::from_secs(1),
        lease: Duration::from_secs(60),
        shutdown_timeout: Duration::from_secs(60),
        concurrency: 4,
        guest_max_active_trades: 3,
    }
}
#[test]
fn worker_settings_reject_zero_values_and_insufficient_lease() {
    assert!(settings().validate().is_ok());
    let mut s = settings();
    s.concurrency = 0;
    assert!(s.validate().is_err());
    let mut s = settings();
    s.concurrency = 17;
    assert!(s.validate().is_err());
    let mut s = settings();
    s.poll_interval = Duration::ZERO;
    assert!(s.validate().is_err());
    let mut s = settings();
    s.lease = Duration::from_secs(49);
    assert!(s.validate().is_err());
    let mut s = settings();
    s.shutdown_timeout = Duration::ZERO;
    assert!(s.validate().is_err());
}

#[derive(Default)]
struct ProbeRepository {
    entered: Notify,
    release: Notify,
    calls: AtomicUsize,
    panic: AtomicBool,
}
#[async_trait]
impl TradeRepository for ProbeRepository {
    async fn publish(&self, _: Listing) -> PortResult<Listing> {
        Err(PortError::Unavailable)
    }
    async fn purchase(&self, _: Purchase, _: Duration) -> PortResult<PurchaseState> {
        Err(PortError::Unavailable)
    }
    async fn get_purchase(&self, _: TradeId, _: Uuid) -> PortResult<PurchaseState> {
        Err(PortError::Unavailable)
    }
    async fn cancel_purchase(&self, _: TradeId, _: Uuid) -> PortResult<PurchaseState> {
        Err(PortError::Unavailable)
    }
    async fn claim(&self, _: Duration) -> PortResult<Option<TradeWork>> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.entered.notify_one();
        assert!(
            !self.panic.load(Ordering::SeqCst),
            "injected worker failure"
        );
        self.release.notified().await;
        Ok(None)
    }
    async fn observe(&self, _: &TradeWork, _: Invoice, _: Duration) -> PortResult<()> {
        Err(PortError::Unavailable)
    }
    async fn finish(&self, _: &TradeWork) -> PortResult<()> {
        Err(PortError::Unavailable)
    }
    async fn retry(&self, _: &TradeWork, _: Duration) -> PortResult<()> {
        Err(PortError::Unavailable)
    }
}
fn service(repo: Arc<ProbeRepository>) -> Arc<TradeService> {
    Arc::new(
        TradeService::new(
            repo,
            Arc::new(crate::adapters::memory::MemoryPaymentRail::default()),
            Duration::from_secs(300),
            Duration::from_secs(1),
            Duration::from_secs(60),
        )
        .unwrap(),
    )
}

#[tokio::test]
async fn shutdown_drains_active_tick_without_claiming_another_job() {
    let repo = Arc::new(ProbeRepository::default());
    let group = WorkerGroup::start(service(repo.clone()), 1, Duration::from_millis(1)).unwrap();
    tokio::time::timeout(Duration::from_secs(2), repo.entered.notified())
        .await
        .unwrap();
    let stop = group.subscribe();
    group.signal_shutdown();
    assert!(*stop.borrow());
    let shutdown = tokio::spawn(group.shutdown(Duration::from_secs(2)));
    tokio::task::yield_now().await;
    assert!(!shutdown.is_finished());
    repo.release.notify_one();
    shutdown.await.unwrap().unwrap();
    assert_eq!(repo.calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn shutdown_deadline_aborts_and_joins_stuck_workers() {
    let repo = Arc::new(ProbeRepository::default());
    let group = WorkerGroup::start(service(repo.clone()), 1, Duration::from_millis(1)).unwrap();
    tokio::time::timeout(Duration::from_secs(2), repo.entered.notified())
        .await
        .unwrap();
    assert!(group.shutdown(Duration::from_millis(10)).await.is_err());
    repo.release.notify_one();
    tokio::task::yield_now().await;
    assert_eq!(repo.calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn unexpected_worker_panic_is_reported_to_supervisor() {
    let repo = Arc::new(ProbeRepository::default());
    repo.panic.store(true, Ordering::SeqCst);
    let mut group = WorkerGroup::start(service(repo), 1, Duration::from_millis(1)).unwrap();
    let error = tokio::time::timeout(Duration::from_secs(2), group.wait_for_exit())
        .await
        .unwrap();
    assert!(error.to_string().contains("exited unexpectedly"));
    group.shutdown(Duration::from_secs(1)).await.unwrap();
}
