//! 1-command local development server with embedded PostgreSQL.
//!
//! Run via:
//!     pnpm server:dev
//! or:
//!     cargo run -p the-rice-server --example dev_server

use std::net::SocketAddr;
use std::time::Duration;

use postgresql_embedded::{PostgreSQL, Settings};
use sqlx::postgres::PgPoolOptions;
use the_rice_server::{build_router, config::ServerConfig, state::AppState, MIGRATOR};
use tokio::net::TcpListener;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt, EnvFilter};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Load .env if present (OS environment variables take precedence)
    let _ = dotenvy::dotenv();

    tracing_subscriber::registry()
        .with(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "dev_server=info,the_rice_server=info,tower_http=info".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let bind_addr: SocketAddr = std::env::var("BIND_ADDR")
        .unwrap_or_else(|_| "127.0.0.1:8080".into())
        .parse()?;

    let mut embedded: Option<PostgreSQL> = None;
    let database_url = match std::env::var("DATABASE_URL") {
        Ok(url) if !url.trim().is_empty() => {
            tracing::info!("Using DATABASE_URL from environment");
            url
        }
        _ => {
            tracing::info!("Starting embedded PostgreSQL for local dev...");
            let mut settings = Settings::default();
            settings.temporary = false;
            let mut pg = PostgreSQL::new(settings);
            pg.setup().await?;
            pg.start().await?;
            let db_name = "therice_dev";
            if !pg.database_exists(db_name).await? {
                pg.create_database(db_name).await?;
            }
            let url = pg.settings().url(db_name);
            tracing::info!(database = db_name, "Embedded PostgreSQL ready");
            embedded = Some(pg);
            url
        }
    };

    let pool = PgPoolOptions::new()
        .max_connections(8)
        .acquire_timeout(Duration::from_secs(30))
        .connect(&database_url)
        .await?;

    MIGRATOR.run(&pool).await?;

    let mut config = ServerConfig::for_tests(database_url);
    config.bind_addr = bind_addr;
    if let Ok(secret) = std::env::var("JWT_SECRET") {
        if secret.len() >= 32 {
            config.jwt_secret = secret;
        }
    }

    let state = AppState::new(pool, config);
    let app = build_router(state);

    let listener = TcpListener::bind(bind_addr).await?;
    tracing::info!(
        url = %format!("http://{}", listener.local_addr()?),
        health = %format!("http://{}/health", listener.local_addr()?),
        "Dev server is ready (press Ctrl+C to stop)"
    );

    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
            tracing::info!("Ctrl+C received, shutting down...");
        })
        .await?;

    if let Some(pg) = embedded {
        let _ = pg.stop().await;
        tracing::info!("Embedded PostgreSQL stopped cleanly");
    }

    Ok(())
}
