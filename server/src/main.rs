use server::{
    app::build_app,
    cache,
    config::Config,
    db::db,
    error::{AppError, HttpResult},
    runtime::{FiberSecrets, RuntimeSettings, TradeRuntime},
    state::AppState,
    telemetry::{init_tracing, shutdown_signal},
};
use std::{future::IntoFuture, path::Path, sync::Arc, time::Duration};
use tokio::net::TcpListener;
use tokio::sync::watch;

async fn guest_cleanup_loop(
    service: Arc<server::guest::GuestSessionService>,
    mut stop: watch::Receiver<bool>,
) {
    let mut interval = tokio::time::interval(Duration::from_secs(60 * 60));
    loop {
        tokio::select! {
            _ = interval.tick() => {
                match service.cleanup().await {
                    Ok(report) => {
                        if report.deleted_sessions > 0 || report.deleted_notifications > 0 {
                            tracing::info!(
                                deleted_sessions = report.deleted_sessions,
                                deleted_notifications = report.deleted_notifications,
                                "guest notification cleanup completed"
                            );
                        }
                    }
                    Err(error) => tracing::warn!(%error, "guest notification cleanup failed"),
                }
            }
            changed = stop.changed() => {
                if changed.is_err() || *stop.borrow() {
                    break;
                }
            }
        }
    }
}

#[tokio::main]
async fn main() -> HttpResult<()> {
    init_tracing()?;
    let config = Config::from_env()?;
    let settings = RuntimeSettings::from_config(&config)?;
    // Never generate a fallback key: outstanding holds depend on this secret.
    let secrets = FiberSecrets::load(
        Path::new(&config.fiber_settlement_key_file),
        config.fiber_auth_token_file.as_deref().map(Path::new),
    )?;
    let pool = db::build_pool(config.postgres_connection_options()?).await?;
    db::run_migrations(&pool).await?;
    let mut redis = cache::build_redis(config.redis_connection_info()?).await?;
    cache::ping(&mut redis).await?;
    let runtime = TradeRuntime::build(pool.clone(), settings, secrets).await?;
    let deadline = runtime.shutdown_timeout();
    let port = config.port;
    let fiber_rpc_url = config.fiber_rpc_url.clone();
    let state = AppState::new(config, pool.clone(), redis, runtime.service.clone())?;
    let guest_service = state.guests.clone();
    let app = build_app(state)?;
    // Bind before spawning workers so a failed HTTP startup processes no jobs.
    let listener = TcpListener::bind(("0.0.0.0", port)).await?;
    let address = listener.local_addr()?;
    tracing::info!(
        address = %address,
        fiber_rpc_url = %fiber_rpc_url,
        "Reworth server started"
    );
    let mut workers = runtime.start()?;
    let (guest_cleanup_stop, guest_cleanup_receiver) = watch::channel(false);
    let guest_cleanup = tokio::spawn(guest_cleanup_loop(guest_service, guest_cleanup_receiver));
    let mut stop = workers.subscribe();
    let server = axum::serve(
        listener,
        app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        let _ = stop.wait_for(|stopping| *stopping).await;
    });
    let mut server = Box::pin(server.into_future());
    let (server_finished, outcome) = tokio::select! {
        result=&mut server=>(true,result.map_err(AppError::from)),
        _=shutdown_signal()=>(false,Ok(())),
        error=workers.wait_for_exit()=>(false,Err(error)),
    };
    workers.signal_shutdown();
    guest_cleanup_stop.send_replace(true);
    let (worker_result, http_result) = tokio::join!(workers.shutdown(deadline), async {
        if server_finished {
            return Ok(());
        }
        tokio::time::timeout(deadline, &mut server)
            .await
            .map_err(|_| AppError::InternalServerError("HTTP shutdown deadline exceeded".into()))?
            .map_err(AppError::from)
    });
    // Do not let lingering HTTP connections make process shutdown unbounded.
    let close_result = tokio::time::timeout(Duration::from_secs(5), pool.close())
        .await
        .map_err(|_| {
            AppError::InternalServerError("database pool shutdown deadline exceeded".into())
        });
    outcome?;
    worker_result?;
    http_result?;
    tokio::time::timeout(deadline, guest_cleanup)
        .await
        .map_err(|_| {
            AppError::InternalServerError("guest cleanup shutdown deadline exceeded".into())
        })?
        .map_err(|_| AppError::InternalServerError("guest cleanup task failed".into()))?;
    close_result?;
    Ok(())
}
