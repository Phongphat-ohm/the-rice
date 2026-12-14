//! End-to-end Phase 2 Custom Rice Milling REST API, Public QR & Stock Ledger integration tests.
//!
//! Run with:
//!     cargo test -p the-rice-server --test custom_milling_api -- --ignored --nocapture

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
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
    extra_header: Option<(&str, &str)>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(tok) = bearer {
        builder = builder.header("authorization", format!("Bearer {tok}"));
    }
    if let Some((k, v)) = extra_header {
        builder = builder.header(k, v);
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
async fn phase2_custom_milling_full_lifecycle_public_qr_and_void_reversal() {
    let mut embedded: Option<PostgreSQL> = None;
    let db_name = format!("therice_cm_p2_{}", Uuid::now_v7().simple());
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
        .max_connections(4)
        .connect(&url)
        .await
        .expect("connect postgres");
    MIGRATOR.run(&pool).await.expect("run migrations");

    let mut cfg = ServerConfig::for_tests(url.clone());
    cfg.web_write_enabled = true;
    cfg.public_qr_rate_limit_max = 3;
    cfg.public_qr_rate_limit_window_secs = 60;

    let app = build_router(AppState::new(pool.clone(), cfg));

    // 1. Bootstrap mill & super_admin
    let (st, boot) = send_json(
        &app,
        Method::POST,
        "/api/v1/setup/bootstrap",
        None,
        None,
        Some(json!({
            "mill_name": "โรงสีทดสอบฝากสี",
            "admin_username": "admin",
            "admin_password": "password123",
            "admin_full_name": "ผู้ดูแลระบบ"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "bootstrap failed: {boot}");

    // Verify web config exposes custom_milling capability when WEB_WRITE_ENABLED=true
    let (st, web_cfg) = send_json(&app, Method::GET, "/api/v1/web/config", None, None, None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(web_cfg["capabilities"]["custom_milling"], true);

    // Login
    let (st, login) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/login",
        None,
        None,
        Some(json!({
            "username": "admin",
            "password": "password123"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "login failed: {login}");
    let token = login["access_token"].as_str().unwrap().to_string();

    // Create a mill warehouse for byproducts
    let (st, mill_wh) = send_json(
        &app,
        Method::POST,
        "/api/v1/warehouses",
        Some(&token),
        None,
        Some(json!({
            "code": "WH-MILL",
            "name": "โกดังโรงสีหลัก",
            "warehouse_kind": "mill",
            "capacity_tons": 500.0
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "create warehouse failed: {mill_wh}");
    let mill_wh_id = mill_wh["id"].as_str().unwrap().to_string();

    // 2. Intake Order #1 (5 bags, 250 kg, paid @ 40/bag = 200 baht)
    let (st, ord1) = send_json(
        &app,
        Method::POST,
        "/api/v1/custom-milling/orders",
        Some(&token),
        None,
        Some(json!({
            "customer_name": "นายสมชาย ใจดี",
            "customer_phone": "081-234-5678",
            "rice_variety": "ข้าวเปลือกหอมมะลิ 105",
            "paddy_bags": 5,
            "paddy_weight_kg": 250.0,
            "fee_mode": "paid",
            "fee_unit": "per_bag",
            "fee_rate": 40.0
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "create order failed: {ord1}");
    let ord1_id = ord1["id"].as_str().unwrap().to_string();
    let ord1_no = ord1["order_no"].as_str().unwrap().to_string();
    let ord1_pub_token = ord1["public_token"].as_str().unwrap().to_string();
    let bags = ord1["bags"].as_array().unwrap();
    assert_eq!(bags.len(), 5);
    assert_eq!(bags[0]["bag_tag_code"], format!("{ord1_no}-01/05"));
    assert_eq!(bags[4]["bag_tag_code"], format!("{ord1_no}-05/05"));
    assert_eq!(ord1["service_fee"], 200.0);

    // Search customer auto-fill by phone
    let (st, custs) = send_json(
        &app,
        Method::GET,
        "/api/v1/custom-milling/customers?q=081234",
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(custs.as_array().unwrap().len(), 1);

    // 3. Create Milling Run & Scan all 5 bags
    let (st, run) = send_json(
        &app,
        Method::POST,
        "/api/v1/custom-milling/runs",
        Some(&token),
        None,
        Some(json!({ "remarks": "รอบเช้า" })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "create run failed: {run}");
    let run_id = run["id"].as_str().unwrap().to_string();

    for bag in bags {
        let tag = bag["bag_tag_code"].as_str().unwrap();
        let (st, scan) = send_json(
            &app,
            Method::POST,
            &format!("/api/v1/custom-milling/runs/{run_id}/scan-bag"),
            Some(&token),
            None,
            Some(json!({ "code": format!("CMBAG:{tag}") })),
        )
        .await;
        assert_eq!(st, StatusCode::OK, "scan bag failed: {scan}");
        assert_eq!(scan["order_status"], "milling");
    }

    // Duplicate bag scan must be rejected
    let first_tag = bags[0]["bag_tag_code"].as_str().unwrap();
    let (st, dup) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/custom-milling/runs/{run_id}/scan-bag"),
        Some(&token),
        None,
        Some(json!({ "code": format!("CMBAG:{first_tag}") })),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST, "duplicate scan should fail: {dup}");

    // 4. Complete Order #1 (operator enters only milled rice kg/bags)
    let (st, completed_ord) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/custom-milling/runs/{run_id}/orders/{ord1_id}/complete"),
        Some(&token),
        None,
        Some(json!({
            "milled_rice_kg": 160.0,
            "milled_rice_bags": 4
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "complete order failed: {completed_ord}");
    assert_eq!(completed_ord["status"], "ready");
    assert_eq!(completed_ord["yield_percent"], 64.0);

    // 5. Close Run with byproducts -> mill warehouse stock IN
    let (st, closed_run) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/custom-milling/runs/{run_id}/close"),
        Some(&token),
        None,
        Some(json!({
            "byproducts": [
                {
                    "kind": "fine_bran",
                    "product_name": "รำละเอียด",
                    "warehouse_id": mill_wh_id,
                    "quantity_kg": 30.0,
                    "belongs_to_mill": true
                },
                {
                    "kind": "husk",
                    "product_name": "แกลบ",
                    "warehouse_id": mill_wh_id,
                    "quantity_kg": 50.0,
                    "belongs_to_mill": true
                }
            ]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "close run failed: {closed_run}");
    assert_eq!(closed_run["status"], "completed");
    assert_eq!(closed_run["total_byproducts_kg"], 80.0);

    // Verify Custody vs Mill stock separation via REST
    let (st, mill_stock) = send_json(
        &app,
        Method::GET,
        "/api/v1/warehouses/stock-summary?warehouse_kind=mill",
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let mill_total: f64 = mill_stock
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["total_kg"].as_f64().unwrap())
        .sum();
    assert!((mill_total - 80.0).abs() < 0.01);

    let (st, custody_stock) = send_json(
        &app,
        Method::GET,
        "/api/v1/warehouses/stock-summary?warehouse_kind=custody",
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let custody_total: f64 = custody_stock
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["total_kg"].as_f64().unwrap())
        .sum();
    assert!((custody_total - 160.0).abs() < 0.01);

    // 6. Public QR Status (PDPA masking + 404 + 429 rate limit)
    let (st, pub_res) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/public/custom-milling/status/{ord1_pub_token}"),
        None,
        Some(("x-forwarded-for", "203.0.113.10")),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "public status failed: {pub_res}");
    assert_eq!(pub_res["customer_phone_masked"], "081-XXX-5678");
    assert!(!pub_res.to_string().contains("081-234-5678"));
    assert!(pub_res.get("id").is_none());

    // Unknown token -> 404 (2nd request from same IP)
    let (st, _) = send_json(
        &app,
        Method::GET,
        "/api/v1/public/custom-milling/status/nonexistent-token-xyz",
        None,
        Some(("x-forwarded-for", "203.0.113.10")),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NOT_FOUND);

    // 3rd request allowed, 4th request from same IP -> 429 Too Many Requests
    let (st, _) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/public/custom-milling/status/{ord1_pub_token}"),
        None,
        Some(("x-forwarded-for", "203.0.113.10")),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    let (st, _) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/public/custom-milling/status/{ord1_pub_token}"),
        None,
        Some(("x-forwarded-for", "203.0.113.10")),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::TOO_MANY_REQUESTS);

    // 7. Staff QR lookup + Partial Pickup + Final Pickup & Fee Payment
    let (st, by_qr) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/custom-milling/orders/by-qr/{ord1_pub_token}"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(by_qr["id"], ord1_id);

    let (st, p1) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/custom-milling/orders/{ord1_id}/pickup"),
        Some(&token),
        None,
        Some(json!({
            "pickup_kg": 80.0,
            "pickup_bags": 2,
            "receiver_name": "นายสมชาย",
            "pay_fee": false
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "partial pickup failed: {p1}");
    assert_eq!(p1["status"], "partial_pickup");
    assert_eq!(p1["remaining_pickup_kg"], 80.0);

    let (st, p2) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/custom-milling/orders/{ord1_id}/pickup"),
        Some(&token),
        None,
        Some(json!({
            "pickup_kg": 80.0,
            "pickup_bags": 2,
            "receiver_name": "นายสมชาย",
            "pay_fee": true,
            "payment_method": "cash"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "final pickup failed: {p2}");
    assert_eq!(p2["status"], "picked_up");
    assert_eq!(p2["payment_status"], "paid");
    assert_eq!(p2["remaining_pickup_kg"], 0.0);

    // 8. Intake Order #2 & Void -> verify stock returns to net 0 and audit logged
    let (st, ord2) = send_json(
        &app,
        Method::POST,
        "/api/v1/custom-milling/orders",
        Some(&token),
        None,
        Some(json!({
            "customer_name": "นางมาลี",
            "customer_phone": "089-999-1111",
            "rice_variety": "ข้าวเหนียว กข6",
            "paddy_bags": 3,
            "paddy_weight_kg": 150.0,
            "fee_mode": "byproduct_exchange"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let ord2_id = ord2["id"].as_str().unwrap().to_string();
    let ord2_no = ord2["order_no"].as_str().unwrap().to_string();

    let (st, voided) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/custom-milling/orders/{ord2_id}/void"),
        Some(&token),
        None,
        Some(json!({ "reason": "ลูกค้าขอยกเลิก" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "void order failed: {voided}");
    assert_eq!(voided["status"], "voided");

    let net_ord2_stock: f64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(quantity_kg), 0)::FLOAT8 FROM stock_movements WHERE reference_no = $1",
    )
    .bind(&ord2_no)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(
        net_ord2_stock.abs() < 0.001,
        "voided order net stock must be 0, got {net_ord2_stock}"
    );

    let void_audit_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM audit_logs WHERE action = 'VOID_CM_ORDER' AND entity_id = $1",
    )
    .bind(&ord2_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(void_audit_count, 1);

    // 9. Reports API
    let (st, rep) = send_json(
        &app,
        Method::GET,
        "/api/v1/custom-milling/reports",
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "reports failed: {rep}");
    assert_eq!(rep["total_orders"], 1);
    assert_eq!(rep["completed_orders"], 1);
    assert_eq!(rep["voided_orders"], 1);
    assert_eq!(rep["total_milled_rice_kg"], 160.0);
    assert_eq!(rep["paid_service_fee"], 200.0);
    assert_eq!(rep["mill_byproducts_kg"], 80.0);

    // 10. Phase 7.2 — RBAC Role Isolation Tests (counter_staff vs miller_staff)
    let mill_id: Uuid = sqlx::query_scalar("SELECT id FROM mills LIMIT 1")
        .fetch_one(&pool)
        .await
        .unwrap();
    let counter_role_id = Uuid::now_v7();
    let miller_role_id = Uuid::now_v7();

    sqlx::query(
        "INSERT INTO roles (id, mill_id, code, name, is_system, is_super_admin)
         VALUES ($1, $2, 'cm_counter_test', 'พนักงานเคาน์เตอร์ฝากสี', FALSE, FALSE),
                ($3, $2, 'cm_miller_test', 'พนักงานหน้าเครื่องสี', FALSE, FALSE)",
    )
    .bind(counter_role_id)
    .bind(mill_id)
    .bind(miller_role_id)
    .execute(&pool)
    .await
    .unwrap();

    for perm in [
        "custom_milling.view",
        "custom_milling.intake",
        "custom_milling.pickup",
    ] {
        sqlx::query("INSERT INTO role_permissions (role_id, permission_key) VALUES ($1, $2)")
            .bind(counter_role_id)
            .bind(perm)
            .execute(&pool)
            .await
            .unwrap();
    }
    for perm in ["custom_milling.view", "custom_milling.mill"] {
        sqlx::query("INSERT INTO role_permissions (role_id, permission_key) VALUES ($1, $2)")
            .bind(miller_role_id)
            .bind(perm)
            .execute(&pool)
            .await
            .unwrap();
    }

    let pw_hash = the_rice_core::auth::hash_password("password123").unwrap();
    sqlx::query(
        "INSERT INTO users (id, mill_id, username, password_hash, full_name, role, role_id, is_active)
         VALUES ($1, $2, 'counter1', $3, 'Counter Staff', 'operator', $4, TRUE),
                ($5, $2, 'miller1', $3, 'Miller Staff', 'operator', $6, TRUE)",
    )
    .bind(Uuid::now_v7())
    .bind(mill_id)
    .bind(&pw_hash)
    .bind(counter_role_id)
    .bind(Uuid::now_v7())
    .bind(miller_role_id)
    .execute(&pool)
    .await
    .unwrap();

    let (st, c_login) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/login",
        None,
        None,
        Some(json!({ "username": "counter1", "password": "password123" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "counter1 login: {c_login}");
    let counter_token = c_login["access_token"].as_str().unwrap().to_string();

    let (st, m_login) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/login",
        None,
        None,
        Some(json!({ "username": "miller1", "password": "password123" })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "miller1 login: {m_login}");
    let miller_token = m_login["access_token"].as_str().unwrap().to_string();

    // counter_staff CAN intake, CANNOT start milling run / void / view reports
    let (st, c_ord) = send_json(
        &app,
        Method::POST,
        "/api/v1/custom-milling/orders",
        Some(&counter_token),
        None,
        Some(json!({
            "customer_name": "ลูกค้ารอบทดสอบสิทธิ์",
            "customer_phone": "082-000-1111",
            "rice_variety": "กข6",
            "paddy_bags": 2,
            "fee_mode": "byproduct_exchange"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "counter1 intake should succeed: {c_ord}");
    let c_ord_id = c_ord["id"].as_str().unwrap().to_string();

    let (st, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/custom-milling/runs",
        Some(&counter_token),
        None,
        Some(json!({ "remarks": "unauthorized run" })),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN, "counter_staff must not start run");

    let (st, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/custom-milling/orders/{c_ord_id}/void"),
        Some(&counter_token),
        None,
        Some(json!({ "reason": "unauthorized void" })),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN, "counter_staff must not void order");

    let (st, _) = send_json(
        &app,
        Method::GET,
        "/api/v1/custom-milling/reports",
        Some(&counter_token),
        None,
        None,
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN, "counter_staff must not read reports");

    // miller_staff CAN start run, CANNOT intake / pickup / void
    let (st, m_run) = send_json(
        &app,
        Method::POST,
        "/api/v1/custom-milling/runs",
        Some(&miller_token),
        None,
        Some(json!({ "remarks": "miller floor run" })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "miller1 start run should succeed: {m_run}");

    let (st, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/custom-milling/orders",
        Some(&miller_token),
        None,
        Some(json!({
            "customer_name": "unauthorized",
            "rice_variety": "กข6",
            "paddy_bags": 1,
            "fee_mode": "byproduct_exchange"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN, "miller_staff must not intake order");

    let (st, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/custom-milling/orders/{c_ord_id}/pickup"),
        Some(&miller_token),
        None,
        Some(json!({ "pickup_kg": 10.0 })),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN, "miller_staff must not pickup");

    let (st, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/custom-milling/orders/{c_ord_id}/void"),
        Some(&miller_token),
        None,
        Some(json!({ "reason": "unauthorized void" })),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN, "miller_staff must not void");

    drop(pool);
    if let Some(pg) = embedded {
        let _ = pg.stop().await;
    }
}
