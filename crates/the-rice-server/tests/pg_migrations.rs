//! Applies the full PostgreSQL migration set and verifies the schema shape.
//!
//! Ignored by default because it downloads an embedded PostgreSQL 16 on first
//! run. Run with:
//!
//!     cargo test -p the-rice-server -- --ignored
//!
//! Set `DATABASE_URL` to use an existing empty database instead of the embedded
//! server.

use postgresql_embedded::{PostgreSQL, Settings};
use sqlx::migrate::Migrator;
use sqlx::postgres::PgPoolOptions;
use sqlx::PgPool;

static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

async fn column_type(pool: &PgPool, table: &str, column: &str) -> String {
    sqlx::query_scalar(
        "SELECT data_type FROM information_schema.columns
         WHERE table_schema = 'public' AND table_name = $1 AND column_name = $2",
    )
    .bind(table)
    .bind(column)
    .fetch_one(pool)
    .await
    .unwrap_or_else(|e| panic!("{table}.{column} missing: {e}"))
}

#[tokio::test]
#[ignore = "downloads embedded PostgreSQL or needs DATABASE_URL"]
async fn postgres_migrations_apply_and_schema_matches() {
    let mut embedded: Option<PostgreSQL> = None;
    let url = match std::env::var("DATABASE_URL") {
        Ok(url) => url,
        Err(_) => {
            let mut pg = PostgreSQL::new(Settings::default());
            pg.setup().await.expect("setup embedded postgres");
            pg.start().await.expect("start embedded postgres");
            pg.create_database("therice_phase2_test")
                .await
                .expect("create database");
            let url = pg.settings().url("therice_phase2_test");
            embedded = Some(pg);
            url
        }
    };

    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&url)
        .await
        .expect("connect to postgres");

    MIGRATOR
        .run(&pool)
        .await
        .expect("sqlx migrations must apply cleanly");
    // Re-running must be a no-op.
    MIGRATOR.run(&pool).await.expect("migrations are re-runnable");

    let expected = [
        "mills",
        "devices",
        "refresh_tokens",
        "roles",
        "role_permissions",
        "users",
        "companies",
        "warehouses",
        "products",
        "weigh_tickets",
        "stock_movements",
        "milling_batches",
        "milling_inputs",
        "milling_outputs",
        "milling_revisions",
        "audit_logs",
        "app_settings",
        "sync_events",
        "sync_conflicts",
        "custom_milling_customers",
        "custom_milling_orders",
        "custom_milling_runs",
        "custom_milling_bags",
        "custom_milling_run_orders",
        "custom_milling_byproducts",
        "custom_milling_pickups",
    ];
    for table in expected {
        let exists: Option<i32> = sqlx::query_scalar(
            "SELECT 1 FROM information_schema.tables
             WHERE table_schema = 'public' AND table_name = $1",
        )
        .bind(table)
        .fetch_optional(&pool)
        .await
        .expect("probe table");
        assert!(exists.is_some(), "table {table} missing after migrations");
    }

    // Every business table is mill-scoped with a UUID mill_id.
    for table in [
        "roles",
        "users",
        "companies",
        "warehouses",
        "products",
        "weigh_tickets",
        "stock_movements",
        "milling_batches",
        "audit_logs",
        "sync_events",
        "custom_milling_customers",
        "custom_milling_orders",
        "custom_milling_runs",
        "custom_milling_bags",
        "custom_milling_run_orders",
        "custom_milling_byproducts",
        "custom_milling_pickups",
    ] {
        assert_eq!(
            column_type(&pool, table, "mill_id").await,
            "uuid",
            "{table}.mill_id must be uuid"
        );
    }
    assert_eq!(column_type(&pool, "roles", "updated_at").await, "timestamp with time zone");
    assert_eq!(column_type(&pool, "audit_logs", "user_id").await, "uuid");
    assert_eq!(column_type(&pool, "warehouses", "warehouse_kind").await, "text");
    assert_eq!(column_type(&pool, "custom_milling_orders", "public_token").await, "text");

    // sync_events.seq is a BIGSERIAL pull cursor.
    let seq_default: String = sqlx::query_scalar(
        "SELECT column_default FROM information_schema.columns
         WHERE table_name = 'sync_events' AND column_name = 'seq'",
    )
    .fetch_one(&pool)
    .await
    .expect("sync_events seq default");
    assert!(seq_default.contains("nextval"), "seq must be BIGSERIAL, got: {seq_default}");

    // Behavioural checks against the constraints.
    let mill = uuid::Uuid::now_v7();
    sqlx::query("INSERT INTO mills (id, name) VALUES ($1, 'โรงสีทดสอบ')")
        .bind(mill)
        .execute(&pool)
        .await
        .expect("insert mill");

    let insert_device = |device: &'static str, station: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query(
                "INSERT INTO devices (id, mill_id, device_id, station_code) VALUES ($1, $2, $3, $4)",
            )
            .bind(uuid::Uuid::now_v7())
            .bind(mill)
            .bind(device)
            .bind(station)
            .execute(&pool)
            .await
        }
    };
    insert_device("dev-a", "S1").await.expect("first device");
    assert!(
        insert_device("dev-b", "S1").await.is_err(),
        "station_code must be unique per mill"
    );
    insert_device("dev-c", "S2").await.expect("second station");

    let insert_ticket = |ticket_no: &'static str, payment: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query(
                "INSERT INTO weigh_tickets (
                    id, mill_id, ticket_no, transaction_type, status, license_plate,
                    company_name_snapshot, product_name_snapshot, time_in, created_by, payment_status
                 ) VALUES ($1, $2, $3, 'buy', 'voided', '80-1234', 'ชาวนา', 'ข้าวเปลือก', now(), 'admin', $4)",
            )
            .bind(uuid::Uuid::now_v7())
            .bind(mill)
            .bind(ticket_no)
            .bind(payment)
            .execute(&pool)
            .await
        }
    };
    insert_ticket("BUY-S1-256912-0001", "voided")
        .await
        .expect("payment_status 'voided' must be accepted");
    assert!(
        insert_ticket("BUY-S1-256912-0001", "voided").await.is_err(),
        "(mill_id, ticket_no) must be unique"
    );
    assert!(
        insert_ticket("BUY-S1-256912-0002", "refunded").await.is_err(),
        "unknown payment_status must be rejected"
    );

    if let Some(pg) = embedded {
        let _ = pg.stop().await;
    }
}
