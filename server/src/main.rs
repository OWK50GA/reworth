use server::{app::build_app, cache, config::Config, db::db, error::HttpResult, state::AppState, telemetry::{init_tracing, shutdown_signal}};
use tokio::net::TcpListener;

#[tokio::main]
async fn main() -> HttpResult<()> {
    // println!("Hello, world!");
    init_tracing()?;
    let config = Config::from_env()?;

    let postgres_options = config.postgres_connection_options()?;
    let pool = db::build_pool(postgres_options).await?;
    db::run_migrations(&pool).await?;

    let redis_info = config.redis_connection_info()?;
    let mut redis = cache::build_redis(redis_info).await?;
    cache::ping(&mut redis).await?;

    let port = config.port;
    let state = AppState::new(config, pool.clone(), redis)?;
    let app = build_app(state)?;

    let listener = TcpListener::bind(("0.0.0.0", port)).await?;
    axum::serve(
        listener, 
        app.into_make_service_with_connect_info::<std::net::SocketAddr>()
    ).with_graceful_shutdown(shutdown_signal())
    .await?;

    pool.close().await;

    Ok(())
}
