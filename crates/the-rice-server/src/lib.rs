//! Cloud sync & REST API server for The Rice (Axum + PostgreSQL, Phase 3+).

pub mod config;
pub mod error;
pub mod middleware;
pub mod routes;
pub mod security;
pub mod services;
pub mod state;

use axum::{
    extract::Request,
    http::{header, HeaderName, HeaderValue, Method},
    middleware::{from_fn, Next},
    response::Response,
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
        // Public Web View config & branding (Phase 6)
        .route("/web/config", get(routes::health::web_config))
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
        )
        // Legacy Offline-to-Online Migration (Phase 5)
        .route("/migration/import", post(routes::migration::import_chunk))
        .route("/migration/parity", get(routes::migration::get_parity))
        // Custom Rice Milling (v2.1 Phase 2)
        .route(
            "/public/custom-milling/status/{public_token}",
            get(routes::custom_milling::public_order_status),
        )
        .route(
            "/custom-milling/customers",
            get(routes::custom_milling::search_customers),
        )
        .route(
            "/custom-milling/orders",
            get(routes::custom_milling::list_orders).post(routes::custom_milling::create_order),
        )
        .route(
            "/custom-milling/orders/by-qr/{code}",
            get(routes::custom_milling::get_order_by_qr),
        )
        .route(
            "/custom-milling/orders/{id}",
            get(routes::custom_milling::get_order),
        )
        .route(
            "/custom-milling/orders/{id}/pickup",
            post(routes::custom_milling::record_pickup),
        )
        .route(
            "/custom-milling/orders/{id}/void",
            post(routes::custom_milling::void_order),
        )
        .route(
            "/custom-milling/runs",
            get(routes::custom_milling::list_runs).post(routes::custom_milling::create_run),
        )
        .route(
            "/custom-milling/runs/{id}",
            get(routes::custom_milling::get_run),
        )
        .route(
            "/custom-milling/runs/{id}/scan-bag",
            post(routes::custom_milling::scan_bag),
        )
        .route(
            "/custom-milling/runs/{id}/orders/{order_id}/complete",
            post(routes::custom_milling::complete_run_order),
        )
        .route(
            "/custom-milling/runs/{id}/close",
            post(routes::custom_milling::close_run),
        )
        .route(
            "/custom-milling/runs/{id}/void",
            post(routes::custom_milling::void_run),
        )
        .route(
            "/custom-milling/reports",
            get(routes::custom_milling::get_reports),
        );

    Router::new()
        .route("/health", get(routes::health::health))
        .nest("/api/v1", api_v1)
        .layer(from_fn(security_headers_middleware))
        .layer(RequestBodyLimitLayer::new(10 * 1024 * 1024)) // 10 MiB max batch body
        .layer(CompressionLayer::new())
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

async fn security_headers_middleware(req: Request, next: Next) -> Response {
    let mut resp = next.run(req).await;
    let headers = resp.headers_mut();
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    resp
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
            HeaderName::from_static("x-bootstrap-token"),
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

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::StatusCode;
    use tower::ServiceExt;

    #[tokio::test]
    async fn test_security_headers_and_strict_cors() {
        let cors = build_cors_layer(&["https://app.therice.example".to_string()]);
        let app = Router::new()
            .route("/ping", get(|| async { "ok" }))
            .layer(from_fn(security_headers_middleware))
            .layer(cors);

        // Allowed origin receives ACAO + security headers
        let req = Request::builder()
            .method(Method::GET)
            .uri("/ping")
            .header(header::ORIGIN, "https://app.therice.example")
            .body(Body::empty())
            .unwrap();
        let resp = app.clone().oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        assert_eq!(
            resp.headers()
                .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
                .and_then(|v| v.to_str().ok()),
            Some("https://app.therice.example")
        );
        assert_eq!(
            resp.headers()
                .get(header::X_CONTENT_TYPE_OPTIONS)
                .and_then(|v| v.to_str().ok()),
            Some("nosniff")
        );
        assert_eq!(
            resp.headers()
                .get(header::X_FRAME_OPTIONS)
                .and_then(|v| v.to_str().ok()),
            Some("DENY")
        );
        assert_eq!(
            resp.headers()
                .get(header::REFERRER_POLICY)
                .and_then(|v| v.to_str().ok()),
            Some("no-referrer")
        );

        // Disallowed origin does NOT receive ACAO
        let bad_req = Request::builder()
            .method(Method::GET)
            .uri("/ping")
            .header(header::ORIGIN, "https://evil.example")
            .body(Body::empty())
            .unwrap();
        let bad_resp = app.oneshot(bad_req).await.unwrap();
        assert_eq!(bad_resp.status(), StatusCode::OK);
        assert!(bad_resp
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .is_none());
    }
}
