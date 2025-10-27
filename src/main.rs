use clap::Parser;
use r6e::config::{CliArgs, Config};
use r6e::coord::{CoordManager, service::CoordServiceState};
use r6e::log::{LogManager, service::LogServiceState};
use std::sync::Arc;
use tracing::info;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt::init();

    let args = CliArgs::parse();
    let config = Config::load(&args.config)?.merge_cli_args(&args);

    info!("Starting r6e node: {}", config.cluster.node_id);
    info!("Listening on {}:{}", config.server.host, config.server.port);
    info!("Roles: {:?}", config.roles);

    let addr = format!("{}:{}", config.server.host, config.server.port);
    let listener = tokio::net::TcpListener::bind(&addr).await?;

    let mut app = axum::Router::new();

    if config.has_role("coord") {
        info!("Starting coordination service");
        let coord_manager = Arc::new(CoordManager::new());
        let coord_state = CoordServiceState {
            manager: coord_manager.clone(),
        };
        
        let coord_router = r6e::coord::service::router(coord_state);
        app = app.merge(coord_router);

        let coord_cleanup = coord_manager.clone();
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(tokio::time::Duration::from_secs(10));
            loop {
                interval.tick().await;
                coord_cleanup.cleanup_expired_leases();
            }
        });
    }

    if config.has_role("log") {
        info!("Starting log service");
        let data_path = std::env::current_dir()?.join("data");
        let log_manager = Arc::new(LogManager::new(data_path, config.log.segment_size)?);
        let log_state = LogServiceState {
            manager: log_manager,
        };
        
        let log_router = r6e::log::service::router(log_state);
        app = app.merge(log_router);
    }

    info!("Server started successfully at {}", addr);
    axum::serve(listener, app).await?;

    Ok(())
}
