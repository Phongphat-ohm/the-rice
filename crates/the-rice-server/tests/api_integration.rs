//! End-to-end Phase 3 API integration tests against PostgreSQL (embedded or DATABASE_URL).
//!
//! Run with:
//!     cargo test -p the-rice-server --test api_integration -- --ignored --nocapture

use std::time::Duration;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use chrono::Utc;
use http_body_util::BodyExt;
use postgresql_embedded::{PostgreSQL, Settings};
use serde_json::{json, Value};
use sqlx::postgres::PgPoolOptions;
use the_rice_core::auth::hash_password;
use the_rice_server::{build_router, config::ServerConfig, state::AppState, MIGRATOR};
use tokio::net::TcpListener;
use tower::ServiceExt;
use uuid::Uuid;

async fn send_json(
    app: &axum::Router,
    method: Method,
    uri: &str,
    bearer: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(tok) = bearer {
        builder = builder.header("authorization", format!("Bearer {tok}"));
    }
    let req = if let Some(b) = body {
        builder
            .header("content-type", "application/json")
            .body(Body::from(b.to_string()))
            .unwrap()
    } else {
        builder.body(Body::empty()).unwrap()
    };

    let resp = app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let json_val = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or_else(|_| json!({ "raw": String::from_utf8_lossy(&bytes) }))
    };
    (status, json_val)
}

#[tokio::test]
#[ignore = "downloads embedded PostgreSQL or needs DATABASE_URL"]
async fn phase3_full_api_sync_sse_and_rbac_integration() {
    let mut embedded: Option<PostgreSQL> = None;
    let db_name = format!("therice_phase3_{}", Uuid::now_v7().simple());
    let url = match std::env::var("DATABASE_URL") {
        Ok(url) => url,
        Err(_) => {
            let mut pg = PostgreSQL::new(Settings::default());
            pg.setup().await.expect("setup embedded postgres");
            pg.start().await.expect("start embedded postgres");
            pg.create_database(&db_name)
                .await
                .expect("create test database");
            let url = pg.settings().url(&db_name);
            embedded = Some(pg);
            url
        }
    };

    let pool = PgPoolOptions::new()
        .max_connections(8)
        .connect(&url)
        .await
        .expect("connect to postgres");

    MIGRATOR.run(&pool).await.expect("run migrations");

    let mut config = ServerConfig::for_tests(url);
    config.web_write_enabled = true;
    let state = AppState::new(pool.clone(), config);
    let app = build_router(state.clone());

    // -----------------------------------------------------------------------
    // 1. Health check (Task 3.1)
    // -----------------------------------------------------------------------
    let (status, health) = send_json(&app, Method::GET, "/health", None, None).await;
    assert_eq!(status, StatusCode::OK, "health: {health}");
    assert_eq!(health["status"], "ok");
    assert_eq!(health["db"], "ok");

    // -----------------------------------------------------------------------
    // 2. Bootstrap + Auth + Refresh Rotation + Reuse Detection (Task 3.2)
    // -----------------------------------------------------------------------
    let (status, boot) = send_json(
        &app,
        Method::POST,
        "/api/v1/setup/bootstrap",
        None,
        Some(json!({
            "mill_name": "โรงสีทดสอบเฟส 3",
            "mill_address": "123 ถ.ข้าวหอม",
            "mill_phone": "081-111-2222",
            "mill_tax_id": "1234567890123",
            "admin_username": "admin",
            "admin_full_name": "ผู้ดูแลระบบ",
            "admin_password": "password1234"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "bootstrap: {boot}");
    let mill_id = Uuid::parse_str(boot["mill_id"].as_str().unwrap()).unwrap();

    // Second bootstrap must fail with 409 Conflict
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/setup/bootstrap",
        None,
        Some(json!({
            "mill_name": "Duplicate",
            "admin_username": "admin2",
            "admin_full_name": "Dup",
            "admin_password": "password1234"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Wrong password -> 401
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/login",
        None,
        Some(json!({ "username": "admin", "password": "wrong" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Valid login
    let (status, login) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/login",
        None,
        Some(json!({ "username": "admin", "password": "password1234", "device_id": "dev-1" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "login: {login}");
    let access_token = login["access_token"].as_str().unwrap().to_string();
    let refresh_1 = login["refresh_token"].as_str().unwrap().to_string();

    // /me
    let (status, me) = send_json(&app, Method::GET, "/api/v1/auth/me", Some(&access_token), None).await;
    assert_eq!(status, StatusCode::OK, "me: {me}");
    assert_eq!(me["username"], "admin");
    assert_eq!(me["is_super_admin"], true);

    // Refresh token rotation
    let (status, rotated) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/refresh",
        None,
        Some(json!({ "refresh_token": refresh_1 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "refresh: {rotated}");
    let refresh_2 = rotated["refresh_token"].as_str().unwrap().to_string();
    assert_ne!(refresh_1, refresh_2);

    // Reuse of old refresh_1 -> 401 AND revokes refresh_2 in the same family
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/refresh",
        None,
        Some(json!({ "refresh_token": refresh_1 })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/refresh",
        None,
        Some(json!({ "refresh_token": refresh_2 })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "family must be revoked after reuse");

    // -----------------------------------------------------------------------
    // 3. Device Registration (Task 3.2)
    // -----------------------------------------------------------------------
    let (status, dev1) = send_json(
        &app,
        Method::POST,
        "/api/v1/devices/register",
        Some(&access_token),
        Some(json!({ "device_id": "dev-1", "station_code": "s1", "device_name": "เครื่องชั่ง 1" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "dev1: {dev1}");
    assert_eq!(dev1["station_code"], "S1");

    // Duplicate station_code for another device -> 409 Conflict
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/devices/register",
        Some(&access_token),
        Some(json!({ "device_id": "dev-2", "station_code": "S1", "device_name": "เครื่องชั่ง 2" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Unique station_code S2 -> 201
    let (status, dev2) = send_json(
        &app,
        Method::POST,
        "/api/v1/devices/register",
        Some(&access_token),
        Some(json!({ "device_id": "dev-2", "station_code": "S2", "device_name": "เครื่องชั่ง 2" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "dev2: {dev2}");
    assert_eq!(dev2["station_code"], "S2");

    // -----------------------------------------------------------------------
    // 4. Sync Push / Pull & Hybrid Conflict Policy (Task 3.3)
    // -----------------------------------------------------------------------
    let wh_id = Uuid::now_v7();
    let comp_id = Uuid::now_v7();
    let prod_id = Uuid::now_v7();
    let ticket_id = Uuid::now_v7();
    let unpaid_ticket_id = Uuid::now_v7();
    let stock_mv_id = Uuid::now_v7();
    let stock_event_id = Uuid::now_v7();
    let now_str = Utc::now().to_rfc3339();

    let (status, push1) = send_json(
        &app,
        Method::POST,
        "/api/v1/sync/push",
        Some(&access_token),
        Some(json!({
            "device_id": "dev-1",
            "events": [
                {
                    "event_id": Uuid::now_v7(),
                    "entity_table": "warehouses",
                    "entity_uuid": wh_id,
                    "operation": "insert",
                    "payload": { "code": "WH01", "name": "โกดัง 1", "capacity_tons": 500.0, "updated_at": "2026-12-13T08:00:00Z" }
                },
                {
                    "event_id": Uuid::now_v7(),
                    "entity_table": "companies",
                    "entity_uuid": comp_id,
                    "operation": "insert",
                    "payload": { "code": "C001", "name": "ชาวนา ก.", "company_type": "supplier", "updated_at": "2026-12-13T08:00:00Z" }
                },
                {
                    "event_id": Uuid::now_v7(),
                    "entity_table": "products",
                    "entity_uuid": prod_id,
                    "operation": "insert",
                    "payload": { "code": "P001", "name": "ข้าวเปลือกหอมมะลิ", "category": "paddy", "default_price": 15.0, "default_warehouse_id": wh_id, "updated_at": "2026-12-13T08:00:00Z" }
                },
                {
                    "event_id": stock_event_id,
                    "entity_table": "stock_movements",
                    "entity_uuid": stock_mv_id,
                    "operation": "insert",
                    "payload": {
                        "warehouse_id": wh_id,
                        "warehouse_name_snapshot": "โกดัง 1",
                        "product_id": prod_id,
                        "product_name_snapshot": "ข้าวเปลือกหอมมะลิ",
                        "product_category_snapshot": "paddy",
                        "movement_type": "in",
                        "quantity_kg": 10000.0,
                        "reference_no": "BUY-S1-256912-0001",
                        "created_by": "admin"
                    }
                },
                {
                    "event_id": Uuid::now_v7(),
                    "entity_table": "weigh_tickets",
                    "entity_uuid": ticket_id,
                    "operation": "insert",
                    "payload": {
                        "ticket_no": "BUY-S1-256912-0001",
                        "queue_code": "S1-Q001",
                        "transaction_type": "buy",
                        "status": "completed",
                        "license_plate": "80-1234",
                        "company_id": comp_id,
                        "company_name_snapshot": "ชาวนา ก.",
                        "product_id": prod_id,
                        "product_name_snapshot": "ข้าวเปลือกหอมมะลิ",
                        "product_category_snapshot": "paddy",
                        "warehouse_id": wh_id,
                        "warehouse_name_snapshot": "โกดัง 1",
                        "time_in": now_str,
                        "time_out": now_str,
                        "weight_in": 15000.0,
                        "weight_out": 5000.0,
                        "net_weight": 10000.0,
                        "remaining_weight": 10000.0,
                        "gross_amount": 150000.0,
                        "net_amount": 150000.0,
                        "payment_status": "paid",
                        "payment_method": "cash",
                        "created_by": "admin",
                        "version": 3,
                        "created_at": now_str,
                        "updated_at": now_str
                    }
                },
                {
                    "event_id": Uuid::now_v7(),
                    "entity_table": "weigh_tickets",
                    "entity_uuid": unpaid_ticket_id,
                    "operation": "insert",
                    "payload": {
                        "ticket_no": "BUY-S1-256912-0002",
                        "queue_code": "S1-Q002",
                        "transaction_type": "buy",
                        "status": "completed",
                        "license_plate": "80-5678",
                        "company_id": comp_id,
                        "company_name_snapshot": "ชาวนา ก.",
                        "product_id": prod_id,
                        "product_name_snapshot": "ข้าวเปลือกหอมมะลิ",
                        "product_category_snapshot": "paddy",
                        "warehouse_id": wh_id,
                        "warehouse_name_snapshot": "โกดัง 1",
                        "time_in": now_str,
                        "time_out": now_str,
                        "weight_in": 8000.0,
                        "weight_out": 3000.0,
                        "net_weight": 5000.0,
                        "remaining_weight": 5000.0,
                        "gross_amount": 75000.0,
                        "net_amount": 75000.0,
                        "payment_status": "unpaid",
                        "created_by": "admin",
                        "version": 2,
                        "created_at": now_str,
                        "updated_at": now_str
                    }
                }
            ]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "push1: {push1}");
    assert_eq!(push1["applied_count"], 6);

    // Replay same stock_movement event_id -> duplicate (no double stock!)
    // Also test LWW older timestamp ignored, and paid vs voided ticket conflict!
    let (status, push2) = send_json(
        &app,
        Method::POST,
        "/api/v1/sync/push",
        Some(&access_token),
        Some(json!({
            "device_id": "dev-2",
            "events": [
                {
                    "event_id": stock_event_id,
                    "entity_table": "stock_movements",
                    "entity_uuid": stock_mv_id,
                    "operation": "insert",
                    "payload": {
                        "warehouse_id": wh_id,
                        "warehouse_name_snapshot": "โกดัง 1",
                        "product_id": prod_id,
                        "product_name_snapshot": "ข้าวเปลือกหอมมะลิ",
                        "movement_type": "in",
                        "quantity_kg": 10000.0
                    }
                },
                {
                    "event_id": Uuid::now_v7(),
                    "entity_table": "companies",
                    "entity_uuid": comp_id,
                    "operation": "update",
                    "payload": { "code": "C001", "name": "ชื่อเก่ากว่า", "company_type": "supplier", "updated_at": "2026-12-13T07:00:00Z" }
                },
                {
                    "event_id": Uuid::now_v7(),
                    "entity_table": "weigh_tickets",
                    "entity_uuid": ticket_id,
                    "operation": "update",
                    "payload": {
                        "ticket_no": "BUY-S1-256912-0001",
                        "transaction_type": "buy",
                        "status": "voided",
                        "payment_status": "voided",
                        "license_plate": "80-1234",
                        "company_name_snapshot": "ชาวนา ก.",
                        "product_name_snapshot": "ข้าวเปลือกหอมมะลิ",
                        "net_weight": 10000.0,
                        "net_amount": 150000.0,
                        "void_reason": "ยกเลิกพร้อมกันจาก S2",
                        "version": 3
                    }
                }
            ]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "push2: {push2}");
    assert_eq!(push2["applied_count"], 0);
    assert_eq!(push2["results"][0]["status"], "duplicate");
    assert_eq!(push2["results"][1]["status"], "duplicate");
    assert_eq!(push2["results"][2]["status"], "conflict");
    let conflict_id = push2["results"][2]["conflict_id"].as_str().unwrap().to_string();

    // Pull delta from cursor 0
    let (status, pull) = send_json(
        &app,
        Method::GET,
        "/api/v1/sync/pull?cursor=0&limit=100",
        Some(&access_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "pull: {pull}");
    assert_eq!(pull["events"].as_array().unwrap().len(), 6);
    assert_eq!(pull["has_more"], false);

    // -----------------------------------------------------------------------
    // 5. Real-Time SSE Stream (< 1s delivery) (Task 3.4)
    // -----------------------------------------------------------------------
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server_app = build_router(state.clone());
    let server_handle = tokio::spawn(async move {
        let _ = axum::serve(listener, server_app).await;
    });

    let client = reqwest::Client::new();
    let mut sse_resp = client
        .get(format!("http://{addr}/api/v1/sync/stream"))
        .bearer_auth(&access_token)
        .send()
        .await
        .expect("connect SSE");
    assert_eq!(sse_resp.status(), reqwest::StatusCode::OK);

    // Wait for initial 'connected' frame
    let first_chunk = tokio::time::timeout(Duration::from_secs(2), sse_resp.chunk())
        .await
        .expect("connected timeout")
        .expect("chunk ok")
        .expect("some bytes");
    let first_text = String::from_utf8_lossy(&first_chunk);
    assert!(first_text.contains("connected"), "expected connected event, got: {first_text}");

    // Push a new company from S1 and assert S2 receives sync_update within < 1s
    let new_comp_id = Uuid::now_v7();
    let push_resp = client
        .post(format!("http://{addr}/api/v1/sync/push"))
        .bearer_auth(&access_token)
        .json(&json!({
            "device_id": "dev-1",
            "events": [{
                "event_id": Uuid::now_v7(),
                "entity_table": "companies",
                "entity_uuid": new_comp_id,
                "operation": "insert",
                "payload": { "code": "C002", "name": "โรงสีคู่ค้า ข.", "company_type": "buyer" }
            }]
        }))
        .send()
        .await
        .expect("push over HTTP");
    assert_eq!(push_resp.status(), reqwest::StatusCode::OK);

    let update_chunk = tokio::time::timeout(Duration::from_secs(1), sse_resp.chunk())
        .await
        .expect("SSE update must arrive in < 1s")
        .expect("chunk ok")
        .expect("some bytes");
    let update_text = String::from_utf8_lossy(&update_chunk);
    assert!(
        update_text.contains("sync_update") && update_text.contains("dev-1"),
        "expected sync_update from dev-1, got: {update_text}"
    );
    server_handle.abort();

    // -----------------------------------------------------------------------
    // 6. Direct REST API, Payments, Conflict Resolution & RBAC (Task 3.5)
    // -----------------------------------------------------------------------
    let (status, dash) = send_json(&app, Method::GET, "/api/v1/dashboard", Some(&access_token), None).await;
    assert_eq!(status, StatusCode::OK, "dashboard: {dash}");
    assert_eq!(dash["today_buy_count"], 2);
    assert_eq!(dash["today_buy_weight"], 15000.0);
    assert_eq!(dash["today_buy_amount"], 225000.0);

    let today = dash["today_date"].as_str().unwrap();
    let (status, rep) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/reports?date_from={today}&date_to={today}"),
        Some(&access_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "reports: {rep}");
    assert_eq!(rep["buy_count"], 2);
    assert_eq!(rep["by_product"].as_array().unwrap().len(), 1);

    let (status, stock) = send_json(
        &app,
        Method::GET,
        "/api/v1/warehouses/stock-summary",
        Some(&access_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "stock: {stock}");
    assert_eq!(stock[0]["total_kg"], 10000.0, "replayed stock_movement must not double-count");

    // Mark unpaid ticket as paid via REST
    let (status, paid_t) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/payments/{unpaid_ticket_id}/pay"),
        Some(&access_token),
        Some(json!({ "payment_method": "transfer", "payment_reference": "REF-999" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "pay: {paid_t}");
    assert_eq!(paid_t["payment_status"], "paid");
    assert_eq!(paid_t["payment_method"], "transfer");

    // List and resolve pending conflict
    let (status, conflicts) = send_json(
        &app,
        Method::GET,
        "/api/v1/conflicts?status=pending",
        Some(&access_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "conflicts: {conflicts}");
    assert_eq!(conflicts.as_array().unwrap().len(), 1);

    let (status, resolved) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/conflicts/{conflict_id}/resolve"),
        Some(&access_token),
        Some(json!({ "action": "keep_server", "note": "ยืนยันการจ่ายเงินแล้ว" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "resolve: {resolved}");
    assert_eq!(resolved["status"], "resolved");

    // RBAC check: operator without settings.general can read dashboard but gets 403 on settings/devices
    let op_role_id: Uuid = sqlx::query_scalar(
        "SELECT id FROM roles WHERE mill_id = $1 AND code = 'operator'",
    )
    .bind(mill_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    let op_hash = hash_password("oper1234").unwrap();
    sqlx::query(
        "INSERT INTO users (id, mill_id, username, password_hash, full_name, role, role_id, is_active)
         VALUES ($1, $2, 'operator1', $3, 'พนักงานชั่ง 1', 'operator', $4, TRUE)",
    )
    .bind(Uuid::now_v7())
    .bind(mill_id)
    .bind(&op_hash)
    .bind(op_role_id)
    .execute(&pool)
    .await
    .unwrap();

    let (status, op_login) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/login",
        None,
        Some(json!({ "username": "operator1", "password": "oper1234" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let op_token = op_login["access_token"].as_str().unwrap();

    let (status, _) = send_json(&app, Method::GET, "/api/v1/dashboard", Some(op_token), None).await;
    assert_eq!(status, StatusCode::OK);

    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/devices/register",
        Some(op_token),
        Some(json!({ "device_id": "dev-3", "station_code": "S3" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // -----------------------------------------------------------------------
    // 7. Phase 5: Idempotent Bulk Migration Import & Parity Verification
    // -----------------------------------------------------------------------
    let mig_wh_id = Uuid::now_v7();
    let mig_mv_id = Uuid::now_v7();
    let mig_chunk = json!({
        "device_id": "dev-1",
        "entity_table": "warehouses",
        "rows": [{
            "uuid": mig_wh_id,
            "payload": { "code": "WH-MIG", "name": "โกดังย้ายข้อมูล", "capacity_tons": 300.0 }
        }]
    });
    let (status, mig1) = send_json(
        &app,
        Method::POST,
        "/api/v1/migration/import",
        Some(&access_token),
        Some(mig_chunk.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "mig1: {mig1}");
    assert_eq!(mig1["applied"], 1);
    assert_eq!(mig1["skipped"], 0);

    // Re-send exact same chunk (network retry) -> 0 applied, 1 skipped (no duplicates!)
    let (status, mig1_retry) = send_json(
        &app,
        Method::POST,
        "/api/v1/migration/import",
        Some(&access_token),
        Some(mig_chunk),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "mig1_retry: {mig1_retry}");
    assert_eq!(mig1_retry["applied"], 0);
    assert_eq!(mig1_retry["skipped"], 1);

    let (status, mig_mv) = send_json(
        &app,
        Method::POST,
        "/api/v1/migration/import",
        Some(&access_token),
        Some(json!({
            "device_id": "dev-1",
            "entity_table": "stock_movements",
            "rows": [{
                "uuid": mig_mv_id,
                "payload": {
                    "warehouse_id": mig_wh_id,
                    "warehouse_name_snapshot": "โกดังย้ายข้อมูล",
                    "product_name_snapshot": "ข้าวเปลือกหอมมะลิ",
                    "movement_type": "in",
                    "quantity_kg": 4500.0,
                    "reference_no": "MIG-001",
                    "created_by": "admin"
                }
            }]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "mig_mv: {mig_mv}");
    assert_eq!(mig_mv["applied"], 1);

    // Parity endpoint reflects exact totals across all warehouses
    let (status, parity) = send_json(
        &app,
        Method::GET,
        "/api/v1/migration/parity",
        Some(&access_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "parity: {parity}");
    assert_eq!(parity["counts"]["warehouses"], 2);
    assert_eq!(parity["counts"]["stock_movements"], 2);
    assert_eq!(parity["buy_count"], 2);
    assert_eq!(parity["buy_net_amount"], 225000.0);

    if let Some(pg) = embedded {
        let _ = pg.stop().await;
    }
}
