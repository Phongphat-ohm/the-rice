//! Cloud sync & REST API server for The Rice (Axum + PostgreSQL, Phase 3+).

pub mod config;
pub mod error;
pub mod middleware;
pub mod routes;
pub mod security;
pub mod services;
pub mod state;

use axum::{
    http::{header, HeaderValue, Method},
    routing::{get, post, put},
    Router,
};
use sqlx::migrate::Migrator;
use tower_http::{
    compression::CompressionLayer,
    cors::{Any, CorsLayer},
    limit::RequestBodyLimitLayer,
    trace::TraceLayer,
};

use crate::state::AppState;

pub const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");

pub static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

pub fn build_router(state: AppState) -> Router {
    let cors = build_cors_layer(&state.config.cors_origins);

    let api_v1 = Router::new()
        // Setup & Auth
        .route("/setup/bootstrap", post(routes::auth::bootstrap))
        .route("/auth/login", post(routes::auth::login))
        .route("/auth/refresh", post(routes::auth::refresh))
        .route("/auth/logout", post(routes::auth::logout))
        .route("/auth/me", get(routes::auth::me))
        .route("/auth/change-password", post(routes::auth::change_password))
        // Devices
        .route("/devices/register", post(routes::auth::register_device))
        .route("/devices", get(routes::auth::list_devices))
        // Sync & Real-Time SSE
        .route("/sync/push", post(routes::sync::push))
        .route("/sync/pull", get(routes::sync::pull))
        .route("/sync/stream", get(routes::stream::sync_stream))
        // Dashboard & Reports
        .route("/dashboard", get(routes::reports::get_dashboard))
        .route("/reports", get(routes::reports::get_reports))
        // Tickets & Payments
        .route("/tickets", get(routes::tickets::list_tickets))
        .route("/tickets/{id}", get(routes::tickets::get_ticket))
        .route(
            "/payments/{ticket_id}/pay",
            post(routes::tickets::mark_ticket_paid),
        )
        // Warehouses & Stock
        .route(
            "/warehouses",
            get(routes::master::list_warehouses).post(routes::master::create_warehouse),
        )
        .route("/warehouses/{id}", put(routes::master::update_warehouse))
        .route(
            "/warehouses/stock-summary",
            get(routes::master::get_warehouse_stock_summary),
        )
        .route(
            "/warehouses/movements",
            get(routes::master::list_stock_movements),
        )
        // Master Data
        .route(
            "/master/companies",
            get(routes::master::list_companies).post(routes::master::create_company),
        )
        .route(
            "/master/companies/{id}",
            put(routes::master::update_company),
        )
        .route(
            "/master/products",
            get(routes::master::list_products).post(routes::master::create_product),
        )
        .route("/master/products/{id}", put(routes::master::update_product))
        // Settings
        .route(
            "/settings",
            get(routes::master::get_settings).put(routes::master::update_settings),
        )
        // Conflicts Queue
        .route("/conflicts", get(routes::conflicts::list_conflicts))
        .route(
            "/conflicts/{id}/resolve",
            post(routes::conflicts::resolve_conflict),
        );

    Router::new()
        .route("/health", get(routes::health::health))
        .nest("/api/v1", api_v1)
        .layer(RequestBodyLimitLayer::new(10 * 1024 * 1024)) // 10 MiB max batch body
        .layer(CompressionLayer::new())
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

fn build_cors_layer(origins: &[String]) -> CorsLayer {
    let base = CorsLayer::new()
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([
            header::AUTHORIZATION,
            header::CONTENT_TYPE,
            header::ACCEPT,
        ]);

    if origins.is_empty() {
        base.allow_origin(Any)
    } else {
        let parsed: Vec<HeaderValue> = origins
            .iter()
            .filter_map(|o| HeaderValue::from_str(o).ok())
            .collect();
        base.allow_origin(parsed)
    }
}
