use clap::Parser;
use r6e::config::{CliArgs, Config};
use r6e::coord::{CoordManager, service::CoordServiceState};
use r6e::kv::{KvManager, service::KvServiceState};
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

    // Initialize log manager first (needed by KV)
    let log_manager = if config.has_role("log") || config.has_role("kv") {
        info!("Initializing log storage");
        let data_path = std::env::current_dir()?.join("data");
        Some(Arc::new(LogManager::new(data_path.clone(), config.log.segment_size)?))
    } else {
        None
    };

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
        let log_state = LogServiceState {
            manager: log_manager.as_ref().unwrap().clone(),
        };
        
        let log_router = r6e::log::service::router(log_state);
        app = app.merge(log_router);
    }

    if config.has_role("kv") {
        info!("Starting KV service");
        let kv_data_path = std::env::current_dir()?.join("data").join("kv");
        let kv_manager = Arc::new(KvManager::new(
            log_manager.as_ref().unwrap().clone(),
            kv_data_path,
        )?);
        let kv_state = KvServiceState {
            manager: kv_manager,
        };
        
        let kv_router = r6e::kv::service::router(kv_state);
        app = app.merge(kv_router);
    }

    info!("Server started successfully at {}", addr);
    axum::serve(listener, app).await?;

    Ok(())
}
