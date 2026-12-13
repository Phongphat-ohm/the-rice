use std::time::Duration;

use sqlx::postgres::PgPoolOptions;
use the_rice_server::{build_router, config::ServerConfig, state::AppState, MIGRATOR};
use tokio::net::TcpListener;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt, EnvFilter};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Load .env if present (OS environment variables take precedence)
    let _ = dotenvy::dotenv();

    let log_format = std::env::var("LOG_FORMAT")
        .unwrap_or_else(|_| "pretty".to_string())
        .to_ascii_lowercase();
    let env_filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| "the_rice_server=info,tower_http=info".into());

    if log_format == "json" {
        tracing_subscriber::registry()
            .with(env_filter)
            .with(tracing_subscriber::fmt::layer().json())
            .init();
    } else {
        tracing_subscriber::registry()
            .with(env_filter)
            .with(tracing_subscriber::fmt::layer())
            .init();
    }

    let config = ServerConfig::from_env()?;
    if config.cors_origins.is_empty() {
        tracing::warn!(
            "CORS_ORIGINS is empty; allowing any origin (*). Set explicit CORS_ORIGINS in production."
        );
    }
    tracing::info!(
        version = the_rice_server::SERVER_VERSION,
        bind_addr = %config.bind_addr,
        log_format = %config.log_format,
        web_write_enabled = config.web_write_enabled,
        "Starting the-rice-server"
    );

    let pool = PgPoolOptions::new()
        .max_connections(config.db_max_connections)
        .acquire_timeout(Duration::from_secs(10))
        .connect(&config.database_url)
        .await?;

    if config.run_migrations {
        tracing::info!("Running PostgreSQL migrations...");
        MIGRATOR.run(&pool).await?;
    }

    let bind_addr = config.bind_addr;
    let state = AppState::new(pool, config);
    let app = build_router(state);

    let listener = TcpListener::bind(bind_addr).await?;
    tracing::info!(addr = %listener.local_addr()?, "Listening for HTTP requests");

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    tracing::info!("Server shut down gracefully");
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sig.recv().await;
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
    tracing::info!("Shutdown signal received");
}
