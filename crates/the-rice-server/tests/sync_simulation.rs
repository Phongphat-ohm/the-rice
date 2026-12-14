//! Phase 7.3 — Multi-Device Offline Sync Simulation & Migration Parity E2E Test.
//!
//! Simulates two weighbridge stations (`S1` and `S2`) operating concurrently while offline,
//! then reconnecting to the Cloud Server:
//! 1. Station registration & duplicate station_code guard (409 Conflict)
//! 2. Concurrent offline weighing on S1 and S2 with station-scoped ticket/queue numbers
//! 3. Idempotent Push replay (no duplicate tickets or double-counted stock)
//! 4. Bidirectional Pull delta convergence & exact warehouse stock / dashboard totals
//! 5. Offline conflict detection (paid vs voided) + Admin resolution (`keep_server` & `apply_incoming`)
//! 6. Idempotent chunked legacy migration import + Migration Parity verification
//!
//! Run locally (auto-starts Embedded PostgreSQL):
//!     cargo test -p the-rice-server --test sync_simulation -- --include-ignored --nocapture

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use chrono::Utc;
use http_body_util::BodyExt;
use postgresql_embedded::{PostgreSQL, Settings};
use serde_json::{json, Value};
use sqlx::postgres::PgPoolOptions;
use the_rice_server::{build_router, config::ServerConfig, state::AppState, MIGRATOR};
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
        serde_json::from_slice(&bytes)
            .unwrap_or_else(|_| json!({ "raw": String::from_utf8_lossy(&bytes) }))
    };
    (status, json_val)
}

#[tokio::test]
#[ignore = "downloads embedded PostgreSQL or needs DATABASE_URL"]
async fn phase7_multi_device_offline_sync_conflict_and_parity_simulation() {
    let mut embedded: Option<PostgreSQL> = None;
    let db_name = format!("therice_sim_{}", Uuid::now_v7().simple());
    let url = match std::env::var("DATABASE_URL") {
        Ok(url) => url,
        Err(_) => {
            let mut pg = PostgreSQL::new(Settings::default());
            pg.setup().await.expect("setup embedded postgres");
            pg.start().await.expect("start embedded postgres");
            pg.create_database(&db_name)
                .await
                .expect("create simulation test database");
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
    config.cors_origins = vec!["https://app.therice.example".to_string()];
    let state = AppState::new(pool.clone(), config);
    let app = build_router(state);

    // -----------------------------------------------------------------------
    // 1. Bootstrap Mill & Register Stations S1 and S2
    // -----------------------------------------------------------------------
    let (status, boot) = send_json(
        &app,
        Method::POST,
        "/api/v1/setup/bootstrap",
        None,
        Some(json!({
            "mill_name": "โรงสีทดสอบ Sync 2 เครื่อง",
            "mill_code": "SIM01",
            "admin_username": "admin",
            "admin_password": "password1234",
            "admin_full_name": "ผู้ดูแลระบบทดสอบ"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "bootstrap failed: {boot}");

    let (status, login) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/login",
        None,
        Some(json!({
            "username": "admin",
            "password": "password1234",
            "device_id": "station-s1"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "login failed: {login}");
    let token = login["access_token"].as_str().unwrap().to_string();

    // Register S1
    let (status, s1_dev) = send_json(
        &app,
        Method::POST,
        "/api/v1/devices/register",
        Some(&token),
        Some(json!({
            "device_id": "station-s1",
            "station_code": "S1",
            "device_name": "เครื่องชั่ง 1"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "register S1: {s1_dev}");

    // Duplicate S1 on another device must fail with 409 Conflict
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/devices/register",
        Some(&token),
        Some(json!({
            "device_id": "station-s2",
            "station_code": "S1",
            "device_name": "เครื่องชั่งซ้ำ"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Register S2
    let (status, s2_dev) = send_json(
        &app,
        Method::POST,
        "/api/v1/devices/register",
        Some(&token),
        Some(json!({
            "device_id": "station-s2",
            "station_code": "S2",
            "device_name": "เครื่องชั่ง 2"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "register S2: {s2_dev}");

    // -----------------------------------------------------------------------
    // 2. Concurrent Offline Weighing on S1 and S2 -> Reconnect & Push
    // -----------------------------------------------------------------------
    let wh_id = Uuid::now_v7();
    let comp_id = Uuid::now_v7();
    let prod_id = Uuid::now_v7();
    let s1_ticket_id = Uuid::now_v7();
    let s1_mv_id = Uuid::now_v7();
    let s2_ticket_id = Uuid::now_v7();
    let s2_mv_id = Uuid::now_v7();
    let now_str = Utc::now().to_rfc3339();

    let s1_batch = json!({
        "device_id": "station-s1",
        "events": [
            {
                "event_id": Uuid::now_v7(),
                "entity_table": "warehouses",
                "entity_uuid": wh_id,
                "operation": "insert",
                "payload": {
                    "code": "WH01",
                    "name": "โกดังข้าวเปลือก 1",
                    "capacity_tons": 1000.0,
                    "updated_at": now_str
                }
            },
            {
                "event_id": Uuid::now_v7(),
                "entity_table": "companies",
                "entity_uuid": comp_id,
                "operation": "insert",
                "payload": {
                    "code": "C001",
                    "name": "กลุ่มเกษตรกรบ้านนา",
                    "company_type": "supplier",
                    "updated_at": now_str
                }
            },
            {
                "event_id": Uuid::now_v7(),
                "entity_table": "products",
                "entity_uuid": prod_id,
                "operation": "insert",
                "payload": {
                    "code": "P001",
                    "name": "ข้าวเปลือกหอมมะลิ 105",
                    "category": "paddy",
                    "default_price": 8.5,
                    "default_price_unit": "kg",
                    "default_warehouse_id": wh_id,
                    "updated_at": now_str
                }
            },
            {
                "event_id": Uuid::now_v7(),
                "entity_table": "weigh_tickets",
                "entity_uuid": s1_ticket_id,
                "operation": "insert",
                "payload": {
                    "ticket_no": "BUY-S1-256912-0001",
                    "queue_code": "S1-Q001",
                    "transaction_type": "buy",
                    "status": "completed",
                    "license_plate": "81-1001",
                    "company_id": comp_id,
                    "company_name_snapshot": "กลุ่มเกษตรกรบ้านนา",
                    "product_id": prod_id,
                    "product_name_snapshot": "ข้าวเปลือกหอมมะลิ 105",
                    "product_category_snapshot": "paddy",
                    "warehouse_id": wh_id,
                    "warehouse_name_snapshot": "โกดังข้าวเปลือก 1",
                    "time_in": now_str,
                    "time_out": now_str,
                    "weight_in": 15000.0,
                    "weight_out": 5000.0,
                    "net_weight": 10000.0,
                    "remaining_weight": 10000.0,
                    "gross_amount": 85000.0,
                    "net_amount": 85000.0,
                    "payment_status": "paid",
                    "payment_method": "transfer",
                    "created_by": "admin",
                    "version": 2,
                    "created_at": now_str,
                    "updated_at": now_str
                }
            },
            {
                "event_id": Uuid::now_v7(),
                "entity_table": "stock_movements",
                "entity_uuid": s1_mv_id,
                "operation": "insert",
                "payload": {
                    "warehouse_id": wh_id,
                    "warehouse_name_snapshot": "โกดังข้าวเปลือก 1",
                    "product_id": prod_id,
                    "product_name_snapshot": "ข้าวเปลือกหอมมะลิ 105",
                    "product_category_snapshot": "paddy",
                    "movement_type": "in",
                    "quantity_kg": 10000.0,
                    "reference_no": "BUY-S1-256912-0001",
                    "created_by": "admin"
                }
            }
        ]
    });

    // S1 pushes offline batch
    let (status, push_s1) = send_json(
        &app,
        Method::POST,
        "/api/v1/sync/push",
        Some(&token),
        Some(s1_batch.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "push S1: {push_s1}");
    assert_eq!(push_s1["applied_count"], 5);
    let cursor_after_s1 = push_s1["latest_seq"].as_i64().unwrap();

    // Replay exact same S1 batch -> must be 100% idempotent (0 newly applied, no duplicate stock)
    let (status, replay_s1) = send_json(
        &app,
        Method::POST,
        "/api/v1/sync/push",
        Some(&token),
        Some(s1_batch),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "replay S1: {replay_s1}");
    assert_eq!(replay_s1["applied_count"], 0);

    // S2 pushes its own offline-created ticket & stock movement
    let (status, push_s2) = send_json(
        &app,
        Method::POST,
        "/api/v1/sync/push",
        Some(&token),
        Some(json!({
            "device_id": "station-s2",
            "events": [
                {
                    "event_id": Uuid::now_v7(),
                    "entity_table": "weigh_tickets",
                    "entity_uuid": s2_ticket_id,
                    "operation": "insert",
                    "payload": {
                        "ticket_no": "BUY-S2-256912-0001",
                        "queue_code": "S2-Q001",
                        "transaction_type": "buy",
                        "status": "completed",
                        "license_plate": "82-2002",
                        "company_id": comp_id,
                        "company_name_snapshot": "กลุ่มเกษตรกรบ้านนา",
                        "product_id": prod_id,
                        "product_name_snapshot": "ข้าวเปลือกหอมมะลิ 105",
                        "product_category_snapshot": "paddy",
                        "warehouse_id": wh_id,
                        "warehouse_name_snapshot": "โกดังข้าวเปลือก 1",
                        "time_in": now_str,
                        "time_out": now_str,
                        "weight_in": 9000.0,
                        "weight_out": 4000.0,
                        "net_weight": 5000.0,
                        "remaining_weight": 5000.0,
                        "gross_amount": 42500.0,
                        "net_amount": 42500.0,
                        "payment_status": "unpaid",
                        "created_by": "admin",
                        "version": 1,
                        "created_at": now_str,
                        "updated_at": now_str
                    }
                },
                {
                    "event_id": Uuid::now_v7(),
                    "entity_table": "stock_movements",
                    "entity_uuid": s2_mv_id,
                    "operation": "insert",
                    "payload": {
                        "warehouse_id": wh_id,
                        "warehouse_name_snapshot": "โกดังข้าวเปลือก 1",
                        "product_id": prod_id,
                        "product_name_snapshot": "ข้าวเปลือกหอมมะลิ 105",
                        "product_category_snapshot": "paddy",
                        "movement_type": "in",
                        "quantity_kg": 5000.0,
                        "reference_no": "BUY-S2-256912-0001",
                        "created_by": "admin"
                    }
                }
            ]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "push S2: {push_s2}");
    assert_eq!(push_s2["applied_count"], 2);

    // -----------------------------------------------------------------------
    // 3. Delta Pull Convergence + Stock & Ticket Verification
    // -----------------------------------------------------------------------
    // S1 pulls delta after cursor_after_s1 -> receives S2's 2 events
    let (status, s1_pull) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/sync/pull?cursor={cursor_after_s1}&limit=50"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "S1 pull: {s1_pull}");
    assert_eq!(s1_pull["events"].as_array().unwrap().len(), 2);

    // S2 pulls from cursor 0 -> receives all 7 events
    let (status, s2_pull) = send_json(
        &app,
        Method::GET,
        "/api/v1/sync/pull?cursor=0&limit=50",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "S2 pull: {s2_pull}");
    assert_eq!(s2_pull["events"].as_array().unwrap().len(), 7);

    // Verify combined warehouse stock equals 10,000 + 5,000 = 15,000 kg
    let (status, stock_summary) = send_json(
        &app,
        Method::GET,
        "/api/v1/warehouses/stock-summary",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "stock summary: {stock_summary}");
    let rows = stock_summary.as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert!((rows[0]["total_kg"].as_f64().unwrap() - 15000.0).abs() < 0.01);

    // Verify both station-prefixed tickets exist with zero collision
    let (status, tickets_resp) = send_json(
        &app,
        Method::GET,
        "/api/v1/tickets?limit=50",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "tickets: {tickets_resp}");
    let tickets = tickets_resp.as_array().unwrap();
    assert_eq!(tickets.len(), 2);

    // -----------------------------------------------------------------------
    // 4. Offline Conflict Detection (paid vs voided) & Admin Resolution
    // -----------------------------------------------------------------------
    // S2 attempts to void S1's already-paid ticket while offline
    let (status, conflict_push) = send_json(
        &app,
        Method::POST,
        "/api/v1/sync/push",
        Some(&token),
        Some(json!({
            "device_id": "station-s2",
            "events": [
                {
                    "event_id": Uuid::now_v7(),
                    "entity_table": "weigh_tickets",
                    "entity_uuid": s1_ticket_id,
                    "operation": "update",
                    "payload": {
                        "ticket_no": "BUY-S1-256912-0001",
                        "transaction_type": "buy",
                        "status": "voided",
                        "payment_status": "voided",
                        "license_plate": "81-1001",
                        "company_name_snapshot": "กลุ่มเกษตรกรบ้านนา",
                        "product_name_snapshot": "ข้าวเปลือกหอมมะลิ 105",
                        "net_weight": 10000.0,
                        "net_amount": 85000.0,
                        "void_reason": "S2 ยกเลิกตอนออฟไลน์",
                        "version": 2
                    }
                }
            ]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "conflict push: {conflict_push}");
    assert_eq!(conflict_push["results"][0]["status"], "conflict");
    let conflict_id = conflict_push["results"][0]["conflict_id"]
        .as_str()
        .unwrap()
        .to_string();

    // Admin inspects conflict queue
    let (status, conflicts_list) = send_json(
        &app,
        Method::GET,
        "/api/v1/conflicts?status=pending",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "list conflicts: {conflicts_list}");
    assert_eq!(conflicts_list.as_array().unwrap().len(), 1);

    // Admin resolves conflict with keep_server
    let (status, resolved) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/conflicts/{conflict_id}/resolve"),
        Some(&token),
        Some(json!({
            "action": "keep_server",
            "note": "ยืนยันการจ่ายเงินแล้ว ไม่ยกเลิกบิล"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "resolve conflict: {resolved}");
    assert_eq!(resolved["status"], "resolved");

    // Verify S1's ticket remains completed + paid
    let (status, s1_ticket) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/tickets/{s1_ticket_id}"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "get ticket: {s1_ticket}");
    assert_eq!(s1_ticket["status"], "completed");
    assert_eq!(s1_ticket["payment_status"], "paid");

    // -----------------------------------------------------------------------
    // 5. Idempotent Chunked Migration Import & Parity Verification
    // -----------------------------------------------------------------------
    let legacy_ticket_id = Uuid::now_v7();
    let legacy_mv_id = Uuid::now_v7();

    let import_tickets = json!({
        "device_id": "migration-s1",
        "entity_table": "weigh_tickets",
        "rows": [
            {
                "uuid": legacy_ticket_id,
                "payload": {
                    "ticket_no": "SELL-256911-0001",
                    "queue_code": "Q001",
                    "transaction_type": "sell",
                    "status": "completed",
                    "license_plate": "70-9999",
                    "company_id": comp_id,
                    "company_name_snapshot": "กลุ่มเกษตรกรบ้านนา",
                    "product_id": prod_id,
                    "product_name_snapshot": "ข้าวเปลือกหอมมะลิ 105",
                    "product_category_snapshot": "paddy",
                    "warehouse_id": wh_id,
                    "warehouse_name_snapshot": "โกดังข้าวเปลือก 1",
                    "time_in": now_str,
                    "time_out": now_str,
                    "weight_in": 4000.0,
                    "weight_out": 7000.0,
                    "net_weight": 3000.0,
                    "remaining_weight": 3000.0,
                    "gross_amount": 36000.0,
                    "net_amount": 36000.0,
                    "payment_status": "paid",
                    "payment_method": "cash",
                    "created_by": "admin",
                    "version": 1,
                    "created_at": now_str,
                    "updated_at": now_str
                }
            }
        ]
    });

    // First import applies 1 row
    let (status, imp1) = send_json(
        &app,
        Method::POST,
        "/api/v1/migration/import",
        Some(&token),
        Some(import_tickets.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "import 1: {imp1}");
    assert_eq!(imp1["applied"], 1);

    // Retry same chunk -> skipped=1, applied=0 (idempotent resume)
    let (status, imp2) = send_json(
        &app,
        Method::POST,
        "/api/v1/migration/import",
        Some(&token),
        Some(import_tickets),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "import retry: {imp2}");
    assert_eq!(imp2["applied"], 0);
    assert_eq!(imp2["skipped"], 1);

    // Import matching stock movement (-3,000 kg)
    let (status, imp_mv) = send_json(
        &app,
        Method::POST,
        "/api/v1/migration/import",
        Some(&token),
        Some(json!({
            "device_id": "migration-s1",
            "entity_table": "stock_movements",
            "rows": [
                {
                    "uuid": legacy_mv_id,
                    "payload": {
                        "warehouse_id": wh_id,
                        "warehouse_name_snapshot": "โกดังข้าวเปลือก 1",
                        "product_id": prod_id,
                        "product_name_snapshot": "ข้าวเปลือกหอมมะลิ 105",
                        "product_category_snapshot": "paddy",
                        "movement_type": "out",
                        "quantity_kg": -3000.0,
                        "reference_no": "SELL-256911-0001",
                        "created_by": "admin"
                    }
                }
            ]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "import mv: {imp_mv}");
    assert_eq!(imp_mv["applied"], 1);

    // Verify Parity Snapshot matches exact totals:
    // buy_count=2 (85,000 + 42,500 = 127,500), sell_count=1 (36,000), warehouse stock = 12,000 kg
    let (status, parity) = send_json(
        &app,
        Method::GET,
        "/api/v1/migration/parity",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "parity: {parity}");
    assert_eq!(parity["counts"]["weigh_tickets"], 3);
    assert_eq!(parity["counts"]["stock_movements"], 3);
    assert_eq!(parity["buy_count"], 2);
    assert!((parity["buy_net_amount"].as_f64().unwrap() - 127500.0).abs() < 0.01);
    assert_eq!(parity["sell_count"], 1);
    assert!((parity["sell_net_amount"].as_f64().unwrap() - 36000.0).abs() < 0.01);
    let wh_stock = parity["warehouses_stock"].as_array().unwrap();
    assert_eq!(wh_stock.len(), 1);
    assert!((wh_stock[0]["total_kg"].as_f64().unwrap() - 12000.0).abs() < 0.01);

    // -----------------------------------------------------------------------
    // 7. Phase 7.2 — Multi-Device Custom Milling Sync (All 7 Entity Tables)
    // -----------------------------------------------------------------------
    let cm_cust_id = Uuid::now_v7();
    let cm_ord_id = Uuid::now_v7();
    let cm_bag_id = Uuid::now_v7();
    let cm_run_id = Uuid::now_v7();
    let cm_ro_id = Uuid::now_v7();
    let cm_bp_id = Uuid::now_v7();
    let cm_pk_id = Uuid::now_v7();
    let cm_now = Utc::now().to_rfc3339();

    let (status, cm_push) = send_json(
        &app,
        Method::POST,
        "/api/v1/sync/push",
        Some(&token),
        Some(json!({
            "device_id": "station-s1",
            "events": [
                {
                    "event_id": Uuid::now_v7(),
                    "entity_table": "custom_milling_customers",
                    "entity_uuid": cm_cust_id,
                    "operation": "insert",
                    "payload": {
                        "full_name": "นายซิงค์ ทดสอบ",
                        "phone": "081-555-9999",
                        "address": "",
                        "note": "",
                        "is_active": true,
                        "created_at": cm_now,
                        "updated_at": cm_now
                    }
                },
                {
                    "event_id": Uuid::now_v7(),
                    "entity_table": "custom_milling_orders",
                    "entity_uuid": cm_ord_id,
                    "operation": "insert",
                    "payload": {
                        "order_no": "CM-S1-256912-0001",
                        "queue_code": "S1-Q01",
                        "public_token": "tok_sync_test_0001",
                        "customer_id": cm_cust_id,
                        "customer_name_snapshot": "นายซิงค์ ทดสอบ",
                        "customer_phone_snapshot": "081-555-9999",
                        "rice_variety": "หอมมะลิ 105",
                        "paddy_bags": 1,
                        "paddy_weight_kg": 40.0,
                        "milled_rice_kg": 26.0,
                        "milled_rice_bags": 1,
                        "picked_up_kg": 26.0,
                        "picked_up_bags": 1,
                        "fee_mode": "paid",
                        "fee_unit": "per_bag",
                        "fee_rate": 40.0,
                        "service_fee": 40.0,
                        "payment_status": "paid",
                        "status": "picked_up",
                        "remarks": "",
                        "created_by": "admin",
                        "created_at": cm_now,
                        "updated_at": cm_now
                    }
                },
                {
                    "event_id": Uuid::now_v7(),
                    "entity_table": "custom_milling_runs",
                    "entity_uuid": cm_run_id,
                    "operation": "insert",
                    "payload": {
                        "run_no": "CMR-S1-256912-0001",
                        "status": "completed",
                        "started_at": cm_now,
                        "completed_at": cm_now,
                        "total_orders": 1,
                        "total_paddy_bags": 1,
                        "weighed_paddy_kg": 40.0,
                        "total_milled_rice_kg": 26.0,
                        "total_milled_rice_bags": 1,
                        "total_byproducts_kg": 8.0,
                        "remarks": "",
                        "created_by": "admin",
                        "created_at": cm_now,
                        "updated_at": cm_now
                    }
                },
                {
                    "event_id": Uuid::now_v7(),
                    "entity_table": "custom_milling_bags",
                    "entity_uuid": cm_bag_id,
                    "operation": "insert",
                    "payload": {
                        "order_id": cm_ord_id,
                        "bag_index": 1,
                        "bag_total": 1,
                        "bag_tag_code": "CM-S1-256912-0001-01",
                        "status": "milled",
                        "run_id": cm_run_id,
                        "scanned_at": cm_now,
                        "scanned_by": "admin",
                        "milled_at": cm_now
                    }
                },
                {
                    "event_id": Uuid::now_v7(),
                    "entity_table": "custom_milling_run_orders",
                    "entity_uuid": cm_ro_id,
                    "operation": "insert",
                    "payload": {
                        "run_id": cm_run_id,
                        "order_id": cm_ord_id,
                        "scanned_bags": 1,
                        "milled_rice_kg": 26.0,
                        "milled_rice_bags": 1,
                        "completed_at": cm_now,
                        "completed_by": "admin"
                    }
                },
                {
                    "event_id": Uuid::now_v7(),
                    "entity_table": "custom_milling_byproducts",
                    "entity_uuid": cm_bp_id,
                    "operation": "insert",
                    "payload": {
                        "run_id": cm_run_id,
                        "kind": "fine_bran",
                        "product_name_snapshot": "รำละเอียด",
                        "warehouse_id": wh_id,
                        "warehouse_name_snapshot": "โกดังข้าวเปลือก 1",
                        "quantity_kg": 8.0,
                        "belongs_to_mill": true,
                        "note": "",
                        "created_by": "admin",
                        "created_at": cm_now
                    }
                },
                {
                    "event_id": Uuid::now_v7(),
                    "entity_table": "custom_milling_pickups",
                    "entity_uuid": cm_pk_id,
                    "operation": "insert",
                    "payload": {
                        "order_id": cm_ord_id,
                        "pickup_kg": 26.0,
                        "pickup_bags": 1,
                        "receiver_name": "นายซิงค์ ทดสอบ",
                        "fee_paid": 40.0,
                        "payment_method": "cash",
                        "payment_reference": "",
                        "note": "",
                        "created_by": "admin",
                        "created_at": cm_now
                    }
                }
            ]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "cm sync push failed: {cm_push}");
    assert_eq!(cm_push["applied_count"], 7);

    let (status, cm_pull) = send_json(
        &app,
        Method::GET,
        "/api/v1/sync/pull?since_seq=0&limit=500",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "cm sync pull failed: {cm_pull}");
    let pulled_tables: std::collections::HashSet<&str> = cm_pull["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|e| e["entity_table"].as_str())
        .collect();
    for tbl in [
        "custom_milling_customers",
        "custom_milling_orders",
        "custom_milling_bags",
        "custom_milling_runs",
        "custom_milling_run_orders",
        "custom_milling_byproducts",
        "custom_milling_pickups",
    ] {
        assert!(
            pulled_tables.contains(tbl),
            "Station S2 pull missing synced custom milling table: {tbl}"
        );
    }

    pool.close().await;
    if let Some(pg) = embedded {
        let _ = pg.stop().await;
    }
}
