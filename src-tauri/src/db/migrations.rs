use chrono::Local;
use rusqlite::{params, Connection};
use uuid::Uuid;

use crate::error::AppResult;
use crate::security::rbac::default_operator_permissions;

fn column_exists(conn: &Connection, table: &str, col: &str) -> bool {
    let sql = format!("PRAGMA table_info({table})");
    let mut stmt = match conn.prepare(&sql) {
        Ok(s) => s,
        Err(_) => return false,
    };
    let rows = stmt
        .query_map([], |r| r.get::<_, String>(1))
        .ok()
        .map(|it| it.filter_map(|x| x.ok()).collect::<Vec<_>>())
        .unwrap_or_default();
    rows.iter().any(|c| c == col)
}

/// Schema creation and non-destructive migrations without auto-seeding.
/// Initial setup is handled by the first-run wizard.
pub fn run_migrations(conn: &Connection) -> AppResult<()> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS users (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            username TEXT NOT NULL UNIQUE,
            password_hash TEXT NOT NULL,
            full_name TEXT NOT NULL,
            role TEXT NOT NULL CHECK(role IN ('admin', 'operator')),
            is_active INTEGER NOT NULL DEFAULT 1,
            must_change_password INTEGER NOT NULL DEFAULT 0,
            created_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS companies (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            code TEXT NOT NULL UNIQUE,
            name TEXT NOT NULL,
            phone TEXT NOT NULL DEFAULT '',
            address TEXT NOT NULL DEFAULT '',
            tax_id TEXT NOT NULL DEFAULT '',
            company_type TEXT NOT NULL DEFAULT 'both' CHECK(company_type IN ('supplier', 'buyer', 'both')),
            is_active INTEGER NOT NULL DEFAULT 1,
            created_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS warehouses (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            code TEXT NOT NULL UNIQUE,
            name TEXT NOT NULL,
            location TEXT NOT NULL DEFAULT '',
            capacity_tons REAL NOT NULL DEFAULT 0,
            is_active INTEGER NOT NULL DEFAULT 1,
            created_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS products (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            code TEXT NOT NULL UNIQUE,
            name TEXT NOT NULL,
            category TEXT NOT NULL CHECK(category IN ('paddy', 'milled_rice', 'broken_rice', 'bran', 'husk', 'other')),
            default_price REAL NOT NULL DEFAULT 0,
            default_price_unit TEXT NOT NULL DEFAULT 'kg' CHECK(default_price_unit IN ('kg', 'ton')),
            default_warehouse_id INTEGER REFERENCES warehouses(id),
            is_active INTEGER NOT NULL DEFAULT 1,
            created_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS doc_sequences (
            transaction_type TEXT NOT NULL,
            year_month TEXT NOT NULL,
            last_seq INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY (transaction_type, year_month)
        );

        CREATE TABLE IF NOT EXISTS queue_sequences (
            queue_date TEXT PRIMARY KEY,
            last_seq INTEGER NOT NULL DEFAULT 0
        );

        CREATE TABLE IF NOT EXISTS weigh_tickets (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            ticket_no TEXT NOT NULL UNIQUE,
            queue_code TEXT NOT NULL DEFAULT '',
            transaction_type TEXT NOT NULL CHECK(transaction_type IN ('buy', 'sell')),
            status TEXT NOT NULL CHECK(status IN ('pending_out', 'completed', 'voided')),
            license_plate TEXT NOT NULL,
            company_id INTEGER REFERENCES companies(id),
            company_name_snapshot TEXT NOT NULL,
            product_id INTEGER REFERENCES products(id),
            product_name_snapshot TEXT NOT NULL,
            product_category_snapshot TEXT NOT NULL DEFAULT 'paddy',
            warehouse_id INTEGER REFERENCES warehouses(id),
            warehouse_name_snapshot TEXT NOT NULL DEFAULT '',
            time_in TEXT NOT NULL,
            time_out TEXT,
            weight_deduct_value REAL NOT NULL DEFAULT 0,
            weight_deduct_mode TEXT NOT NULL DEFAULT 'percent' CHECK(weight_deduct_mode IN ('percent', 'kg')),
            unit_price REAL NOT NULL DEFAULT 0,
            price_unit TEXT NOT NULL DEFAULT 'kg' CHECK(price_unit IN ('kg', 'ton')),
            money_deduct_value REAL NOT NULL DEFAULT 0,
            money_deduct_mode TEXT NOT NULL DEFAULT 'flat' CHECK(money_deduct_mode IN ('flat', 'per_ton')),
            weight_in REAL NOT NULL DEFAULT 0,
            weight_out REAL NOT NULL DEFAULT 0,
            net_weight REAL NOT NULL DEFAULT 0,
            weight_deduct_amount REAL NOT NULL DEFAULT 0,
            remaining_weight REAL NOT NULL DEFAULT 0,
            gross_amount REAL NOT NULL DEFAULT 0,
            money_deduct_amount REAL NOT NULL DEFAULT 0,
            net_amount REAL NOT NULL DEFAULT 0,
            remarks TEXT NOT NULL DEFAULT '',
            payment_status TEXT NOT NULL DEFAULT 'unpaid' CHECK(payment_status IN ('unpaid', 'paid', 'voided')),
            payment_method TEXT NOT NULL DEFAULT '',
            payment_reference TEXT NOT NULL DEFAULT '',
            paid_at TEXT,
            paid_by TEXT,
            void_reason TEXT,
            voided_by TEXT,
            voided_at TEXT,
            created_by TEXT NOT NULL,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS stock_movements (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            warehouse_id INTEGER NOT NULL REFERENCES warehouses(id),
            warehouse_name_snapshot TEXT NOT NULL,
            product_id INTEGER REFERENCES products(id),
            product_name_snapshot TEXT NOT NULL,
            product_category_snapshot TEXT NOT NULL DEFAULT 'paddy',
            movement_type TEXT NOT NULL CHECK(movement_type IN ('in', 'out', 'adjust', 'transfer_in', 'transfer_out', 'void_reversal')),
            quantity_kg REAL NOT NULL,
            reference_no TEXT NOT NULL DEFAULT '',
            note TEXT NOT NULL DEFAULT '',
            created_by TEXT NOT NULL,
            created_at TEXT NOT NULL
        );

        CREATE INDEX IF NOT EXISTS idx_tickets_status ON weigh_tickets(status);
        CREATE INDEX IF NOT EXISTS idx_tickets_type_date ON weigh_tickets(transaction_type, created_at);
        CREATE INDEX IF NOT EXISTS idx_tickets_created_at ON weigh_tickets(created_at DESC);
        CREATE INDEX IF NOT EXISTS idx_tickets_plate ON weigh_tickets(license_plate);
        CREATE INDEX IF NOT EXISTS idx_stock_wh_prod ON stock_movements(warehouse_id, product_name_snapshot);
        CREATE INDEX IF NOT EXISTS idx_stock_wh_prod_id ON stock_movements(warehouse_id, product_id);

        CREATE TABLE IF NOT EXISTS audit_logs (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            user_id INTEGER NOT NULL,
            username TEXT NOT NULL,
            action TEXT NOT NULL,
            entity_type TEXT NOT NULL,
            entity_id TEXT NOT NULL,
            before_json TEXT,
            after_json TEXT,
            created_at TEXT NOT NULL
        );

        CREATE INDEX IF NOT EXISTS idx_audit_created ON audit_logs(created_at DESC);

        CREATE TABLE IF NOT EXISTS error_logs (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            operation TEXT NOT NULL,
            username TEXT NOT NULL DEFAULT 'system',
            error_message TEXT NOT NULL,
            context TEXT NOT NULL DEFAULT '',
            created_at TEXT NOT NULL
        );

        CREATE INDEX IF NOT EXISTS idx_error_logs_created ON error_logs(created_at DESC);

        CREATE TABLE IF NOT EXISTS app_settings (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS milling_batches (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            batch_no TEXT NOT NULL UNIQUE,
            status TEXT NOT NULL CHECK(status IN ('in_progress', 'completed', 'voided')),
            started_at TEXT NOT NULL,
            completed_at TEXT,
            total_input_kg REAL NOT NULL DEFAULT 0,
            total_output_kg REAL NOT NULL DEFAULT 0,
            milled_rice_kg REAL NOT NULL DEFAULT 0,
            loss_kg REAL NOT NULL DEFAULT 0,
            loss_percent REAL NOT NULL DEFAULT 0,
            yield_percent REAL NOT NULL DEFAULT 0,
            milled_rice_percent REAL NOT NULL DEFAULT 0,
            remarks TEXT NOT NULL DEFAULT '',
            void_reason TEXT,
            voided_by TEXT,
            voided_at TEXT,
            created_by TEXT NOT NULL,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS milling_inputs (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            batch_id INTEGER NOT NULL REFERENCES milling_batches(id) ON DELETE CASCADE,
            warehouse_id INTEGER NOT NULL REFERENCES warehouses(id),
            warehouse_name_snapshot TEXT NOT NULL,
            product_id INTEGER REFERENCES products(id),
            product_name_snapshot TEXT NOT NULL,
            product_category_snapshot TEXT NOT NULL DEFAULT 'paddy',
            quantity_kg REAL NOT NULL
        );

        CREATE TABLE IF NOT EXISTS milling_outputs (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            batch_id INTEGER NOT NULL REFERENCES milling_batches(id) ON DELETE CASCADE,
            warehouse_id INTEGER NOT NULL REFERENCES warehouses(id),
            warehouse_name_snapshot TEXT NOT NULL,
            product_id INTEGER REFERENCES products(id),
            product_name_snapshot TEXT NOT NULL,
            product_category_snapshot TEXT NOT NULL DEFAULT 'milled_rice',
            quantity_kg REAL NOT NULL,
            yield_percent REAL NOT NULL DEFAULT 0
        );

        CREATE INDEX IF NOT EXISTS idx_milling_status_date ON milling_batches(status, created_at DESC);
        CREATE INDEX IF NOT EXISTS idx_milling_inputs_batch ON milling_inputs(batch_id);
        CREATE INDEX IF NOT EXISTS idx_milling_outputs_batch ON milling_outputs(batch_id);

        CREATE TABLE IF NOT EXISTS milling_revisions (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            batch_id INTEGER NOT NULL REFERENCES milling_batches(id) ON DELETE CASCADE,
            revision_no INTEGER NOT NULL,
            reason TEXT NOT NULL,
            summary_note TEXT NOT NULL,
            before_json TEXT NOT NULL,
            after_json TEXT NOT NULL,
            edited_by TEXT NOT NULL,
            edited_at TEXT NOT NULL
        );

        CREATE INDEX IF NOT EXISTS idx_milling_revisions_batch ON milling_revisions(batch_id, revision_no DESC);

        CREATE TABLE IF NOT EXISTS roles (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            code TEXT NOT NULL UNIQUE,
            name TEXT NOT NULL,
            description TEXT NOT NULL DEFAULT '',
            is_system INTEGER NOT NULL DEFAULT 0,
            is_super_admin INTEGER NOT NULL DEFAULT 0,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS role_permissions (
            role_id INTEGER NOT NULL REFERENCES roles(id) ON DELETE CASCADE,
            permission_key TEXT NOT NULL,
            PRIMARY KEY (role_id, permission_key)
        );

        CREATE TABLE IF NOT EXISTS user_permission_overrides (
            user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            permission_key TEXT NOT NULL,
            effect TEXT NOT NULL CHECK(effect IN ('grant', 'deny')),
            PRIMARY KEY (user_id, permission_key)
        );
        ",
    )?;

    // Non-destructive v1/v2 -> v3 column upgrades
    if !column_exists(conn, "weigh_tickets", "warehouse_id") {
        conn.execute(
            "ALTER TABLE weigh_tickets ADD COLUMN warehouse_id INTEGER REFERENCES warehouses(id)",
            [],
        )?;
    }
    if !column_exists(conn, "weigh_tickets", "warehouse_name_snapshot") {
        conn.execute(
            "ALTER TABLE weigh_tickets ADD COLUMN warehouse_name_snapshot TEXT NOT NULL DEFAULT ''",
            [],
        )?;
    }
    if !column_exists(conn, "weigh_tickets", "queue_code") {
        conn.execute(
            "ALTER TABLE weigh_tickets ADD COLUMN queue_code TEXT NOT NULL DEFAULT ''",
            [],
        )?;
    }
    if !column_exists(conn, "products", "default_warehouse_id") {
        conn.execute(
            "ALTER TABLE products ADD COLUMN default_warehouse_id INTEGER REFERENCES warehouses(id)",
            [],
        )?;
    }
    if !column_exists(conn, "weigh_tickets", "payment_status") {
        conn.execute(
            "ALTER TABLE weigh_tickets ADD COLUMN payment_status TEXT NOT NULL DEFAULT 'unpaid'",
            [],
        )?;
    }
    if !column_exists(conn, "weigh_tickets", "payment_method") {
        conn.execute(
            "ALTER TABLE weigh_tickets ADD COLUMN payment_method TEXT NOT NULL DEFAULT ''",
            [],
        )?;
    }
    if !column_exists(conn, "weigh_tickets", "payment_reference") {
        conn.execute(
            "ALTER TABLE weigh_tickets ADD COLUMN payment_reference TEXT NOT NULL DEFAULT ''",
            [],
        )?;
    }
    if !column_exists(conn, "weigh_tickets", "paid_at") {
        conn.execute("ALTER TABLE weigh_tickets ADD COLUMN paid_at TEXT", [])?;
    }
    if !column_exists(conn, "weigh_tickets", "paid_by") {
        conn.execute("ALTER TABLE weigh_tickets ADD COLUMN paid_by TEXT", [])?;
    }

    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_tickets_queue_code ON weigh_tickets(queue_code)",
        [],
    )?;

    migrate_weigh_tickets_payment_status_check(conn)?;

    // RBAC migration: add role_id to users, seed default system roles, and backfill legacy users
    if !column_exists(conn, "users", "role_id") {
        conn.execute(
            "ALTER TABLE users ADD COLUMN role_id INTEGER REFERENCES roles(id)",
            [],
        )?;
    }

    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_users_role_id ON users(role_id)",
        [],
    )?;

    let now = Local::now().to_rfc3339();
    conn.execute(
        "INSERT OR IGNORE INTO roles (code, name, description, is_system, is_super_admin, created_at, updated_at)
         VALUES ('super_admin', 'ผู้ดูแลระบบสูงสุด', 'สิทธิ์เต็มทุกฟังก์ชันในระบบ (ไม่สามารถลบหรือตัดสิทธิ์ได้)', 1, 1, ?1, ?1)",
        params![now],
    )?;

    let op_inserted = conn.execute(
        "INSERT OR IGNORE INTO roles (code, name, description, is_system, is_super_admin, created_at, updated_at)
         VALUES ('operator', 'พนักงานทั่วไป', 'สิทธิ์ปฏิบัติงานประจำวัน (รับซื้อ ขาย ชำระเงิน สีข้าว คลังสินค้า และรายงาน)', 1, 0, ?1, ?1)",
        params![now],
    )?;

    let super_admin_role_id: i64 = conn.query_row(
        "SELECT id FROM roles WHERE code = 'super_admin'",
        [],
        |r| r.get(0),
    )?;
    let operator_role_id: i64 = conn.query_row(
        "SELECT id FROM roles WHERE code = 'operator'",
        [],
        |r| r.get(0),
    )?;

    // Only seed default operator permissions when the operator role is newly created
    if op_inserted > 0 {
        for perm in default_operator_permissions() {
            conn.execute(
                "INSERT OR IGNORE INTO role_permissions (role_id, permission_key) VALUES (?1, ?2)",
                params![operator_role_id, perm],
            )?;
        }
    }

    // Backfill legacy users that don't have role_id assigned yet (including old backups)
    conn.execute(
        "UPDATE users SET role_id = ?1 WHERE role_id IS NULL AND role = 'admin'",
        params![super_admin_role_id],
    )?;
    conn.execute(
        "UPDATE users SET role_id = ?1 WHERE role_id IS NULL",
        params![operator_role_id],
    )?;

    // Backfill legacy rows that have product_id IS NULL by matching current product name
    // so renaming a product never splits historical stock or milling records.
    conn.execute_batch(
        "
        UPDATE stock_movements
        SET product_id = (SELECT p.id FROM products p WHERE p.name = stock_movements.product_name_snapshot LIMIT 1)
        WHERE product_id IS NULL;

        UPDATE weigh_tickets
        SET product_id = (SELECT p.id FROM products p WHERE p.name = weigh_tickets.product_name_snapshot LIMIT 1)
        WHERE product_id IS NULL;

        UPDATE milling_inputs
        SET product_id = (SELECT p.id FROM products p WHERE p.name = milling_inputs.product_name_snapshot LIMIT 1)
        WHERE product_id IS NULL;

        UPDATE milling_outputs
        SET product_id = (SELECT p.id FROM products p WHERE p.name = milling_outputs.product_name_snapshot LIMIT 1)
        WHERE product_id IS NULL;
        ",
    )?;

    migrate_custom_milling_schema(conn)?;
    migrate_sync_metadata(conn)?;
    migrate_sync_infrastructure(conn)?;
    migrate_station_sequences(conn)?;

    Ok(())
}

/// Additive, non-destructive Phase 1 Custom Rice Milling schema:
/// - Extends `warehouses` with `warehouse_kind ('mill' | 'custody')`
/// - Creates all 7 `custom_milling_*` tables matching PostgreSQL `0003_custom_milling.sql`
/// - Seeds a default Custody Warehouse (`CUSTODY`) when none exists yet
fn migrate_custom_milling_schema(conn: &Connection) -> AppResult<()> {
    if !column_exists(conn, "warehouses", "warehouse_kind") {
        conn.execute(
            "ALTER TABLE warehouses ADD COLUMN warehouse_kind TEXT NOT NULL DEFAULT 'mill'",
            [],
        )?;
    }

    conn.execute_batch(
        "
        CREATE INDEX IF NOT EXISTS idx_warehouses_kind
            ON warehouses(warehouse_kind);

        CREATE TABLE IF NOT EXISTS custom_milling_customers (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            full_name TEXT NOT NULL,
            phone TEXT NOT NULL DEFAULT '',
            phone_normalized TEXT NOT NULL DEFAULT '',
            address TEXT NOT NULL DEFAULT '',
            note TEXT NOT NULL DEFAULT '',
            is_active INTEGER NOT NULL DEFAULT 1,
            created_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_cm_customers_phone
            ON custom_milling_customers(phone_normalized);
        CREATE INDEX IF NOT EXISTS idx_cm_customers_name
            ON custom_milling_customers(full_name);

        CREATE TABLE IF NOT EXISTS custom_milling_orders (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            order_no TEXT NOT NULL UNIQUE,
            queue_code TEXT NOT NULL DEFAULT '',
            public_token TEXT NOT NULL UNIQUE,
            customer_id INTEGER REFERENCES custom_milling_customers(id),
            customer_name_snapshot TEXT NOT NULL,
            customer_phone_snapshot TEXT NOT NULL DEFAULT '',
            product_id INTEGER REFERENCES products(id),
            rice_variety_snapshot TEXT NOT NULL,
            custody_warehouse_id INTEGER REFERENCES warehouses(id),
            custody_warehouse_name_snapshot TEXT NOT NULL DEFAULT '',
            paddy_bags INTEGER NOT NULL CHECK (paddy_bags > 0),
            paddy_weight_kg REAL,
            milled_rice_kg REAL NOT NULL DEFAULT 0,
            milled_rice_bags INTEGER,
            yield_percent REAL,
            picked_up_kg REAL NOT NULL DEFAULT 0,
            picked_up_bags INTEGER NOT NULL DEFAULT 0,
            fee_mode TEXT NOT NULL DEFAULT 'byproduct_exchange'
                CHECK (fee_mode IN ('paid', 'byproduct_exchange')),
            fee_unit TEXT NOT NULL DEFAULT 'per_bag'
                CHECK (fee_unit IN ('per_kg', 'per_bag', 'flat')),
            fee_rate REAL NOT NULL DEFAULT 0,
            service_fee REAL NOT NULL DEFAULT 0,
            payment_status TEXT NOT NULL DEFAULT 'unpaid'
                CHECK (payment_status IN ('unpaid', 'paid', 'waived', 'voided')),
            payment_method TEXT NOT NULL DEFAULT ''
                CHECK (payment_method IN ('', 'cash', 'transfer', 'cheque')),
            payment_reference TEXT NOT NULL DEFAULT '',
            paid_at TEXT,
            paid_by TEXT,
            status TEXT NOT NULL DEFAULT 'queued'
                CHECK (status IN ('queued', 'milling', 'ready', 'partial_pickup', 'picked_up', 'voided')),
            remarks TEXT NOT NULL DEFAULT '',
            void_reason TEXT,
            voided_by TEXT,
            voided_at TEXT,
            created_by TEXT NOT NULL,
            created_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_cm_orders_status_date
            ON custom_milling_orders(status, created_at DESC);
        CREATE INDEX IF NOT EXISTS idx_cm_orders_queue
            ON custom_milling_orders(queue_code);
        CREATE INDEX IF NOT EXISTS idx_cm_orders_customer
            ON custom_milling_orders(customer_id);
        CREATE INDEX IF NOT EXISTS idx_cm_orders_phone
            ON custom_milling_orders(customer_phone_snapshot);

        CREATE TABLE IF NOT EXISTS custom_milling_runs (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            run_no TEXT NOT NULL UNIQUE,
            status TEXT NOT NULL DEFAULT 'open'
                CHECK (status IN ('open', 'completed', 'voided')),
            started_at TEXT NOT NULL,
            completed_at TEXT,
            total_orders INTEGER NOT NULL DEFAULT 0,
            total_paddy_bags INTEGER NOT NULL DEFAULT 0,
            weighed_paddy_kg REAL NOT NULL DEFAULT 0,
            total_milled_rice_kg REAL NOT NULL DEFAULT 0,
            total_milled_rice_bags INTEGER NOT NULL DEFAULT 0,
            total_byproducts_kg REAL NOT NULL DEFAULT 0,
            milled_rice_yield_percent REAL,
            remarks TEXT NOT NULL DEFAULT '',
            void_reason TEXT,
            voided_by TEXT,
            voided_at TEXT,
            created_by TEXT NOT NULL,
            created_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_cm_runs_status_date
            ON custom_milling_runs(status, created_at DESC);

        CREATE TABLE IF NOT EXISTS custom_milling_bags (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            order_id INTEGER NOT NULL REFERENCES custom_milling_orders(id) ON DELETE CASCADE,
            bag_index INTEGER NOT NULL CHECK (bag_index > 0),
            bag_total INTEGER NOT NULL CHECK (bag_total > 0),
            bag_tag_code TEXT NOT NULL UNIQUE,
            status TEXT NOT NULL DEFAULT 'waiting'
                CHECK (status IN ('waiting', 'scanned', 'milled', 'voided')),
            run_id INTEGER REFERENCES custom_milling_runs(id),
            scanned_at TEXT,
            scanned_by TEXT,
            milled_at TEXT,
            created_at TEXT NOT NULL,
            UNIQUE (order_id, bag_index)
        );
        CREATE INDEX IF NOT EXISTS idx_cm_bags_order
            ON custom_milling_bags(order_id);
        CREATE INDEX IF NOT EXISTS idx_cm_bags_status
            ON custom_milling_bags(status);
        CREATE INDEX IF NOT EXISTS idx_cm_bags_run
            ON custom_milling_bags(run_id);

        CREATE TABLE IF NOT EXISTS custom_milling_run_orders (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            run_id INTEGER NOT NULL REFERENCES custom_milling_runs(id) ON DELETE CASCADE,
            order_id INTEGER NOT NULL REFERENCES custom_milling_orders(id) ON DELETE CASCADE,
            scanned_bags INTEGER NOT NULL DEFAULT 0,
            milled_rice_kg REAL NOT NULL DEFAULT 0,
            milled_rice_bags INTEGER,
            completed_at TEXT,
            completed_by TEXT,
            created_at TEXT NOT NULL,
            UNIQUE (run_id, order_id)
        );
        CREATE INDEX IF NOT EXISTS idx_cm_run_orders_run
            ON custom_milling_run_orders(run_id);
        CREATE INDEX IF NOT EXISTS idx_cm_run_orders_order
            ON custom_milling_run_orders(order_id);

        CREATE TABLE IF NOT EXISTS custom_milling_byproducts (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            run_id INTEGER NOT NULL REFERENCES custom_milling_runs(id) ON DELETE CASCADE,
            kind TEXT NOT NULL
                CHECK (kind IN ('fine_bran', 'coarse_bran', 'broken_rice', 'husk', 'other')),
            product_id INTEGER REFERENCES products(id),
            product_name_snapshot TEXT NOT NULL,
            warehouse_id INTEGER REFERENCES warehouses(id),
            warehouse_name_snapshot TEXT NOT NULL DEFAULT '',
            quantity_kg REAL NOT NULL CHECK (quantity_kg > 0),
            belongs_to_mill INTEGER NOT NULL DEFAULT 1,
            note TEXT NOT NULL DEFAULT '',
            created_by TEXT NOT NULL,
            created_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_cm_byproducts_run
            ON custom_milling_byproducts(run_id);
        CREATE INDEX IF NOT EXISTS idx_cm_byproducts_date
            ON custom_milling_byproducts(created_at DESC);

        CREATE TABLE IF NOT EXISTS custom_milling_pickups (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            order_id INTEGER NOT NULL REFERENCES custom_milling_orders(id) ON DELETE CASCADE,
            pickup_kg REAL NOT NULL DEFAULT 0 CHECK (pickup_kg >= 0),
            pickup_bags INTEGER NOT NULL DEFAULT 0 CHECK (pickup_bags >= 0),
            receiver_name TEXT NOT NULL DEFAULT '',
            fee_paid REAL NOT NULL DEFAULT 0,
            payment_method TEXT NOT NULL DEFAULT ''
                CHECK (payment_method IN ('', 'cash', 'transfer', 'cheque')),
            payment_reference TEXT NOT NULL DEFAULT '',
            note TEXT NOT NULL DEFAULT '',
            created_by TEXT NOT NULL,
            created_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_cm_pickups_order
            ON custom_milling_pickups(order_id);
        CREATE INDEX IF NOT EXISTS idx_cm_pickups_date
            ON custom_milling_pickups(created_at DESC);
        ",
    )?;

    // Ensure at least one Custody Warehouse exists so custom milling intake works out of the box.
    let custody_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM warehouses WHERE warehouse_kind = 'custody'",
        [],
        |r| r.get(0),
    )?;
    if custody_count == 0 {
        let code_taken: i64 = conn.query_row(
            "SELECT COUNT(*) FROM warehouses WHERE code = 'CUSTODY'",
            [],
            |r| r.get(0),
        )?;
        if code_taken == 0 {
            let now = Local::now().to_rfc3339();
            conn.execute(
                "INSERT INTO warehouses (code, name, location, capacity_tons, warehouse_kind, is_active, created_at)
                 VALUES ('CUSTODY', 'คลังรับฝากสีข้าว', 'จุดรับฝากสีข้าว', 0, 'custody', 1, ?1)",
                params![now],
            )?;
        }
    }

    Ok(())
}

/// Tables that participate in multi-device Cloud Sync (matches the-rice-core
/// `SyncEntityClass` categories: append-only, state-machine and LWW master data).
const SYNC_ENTITY_TABLES: &[&str] = &[
    "users",
    "companies",
    "warehouses",
    "products",
    "weigh_tickets",
    "stock_movements",
    "audit_logs",
    "milling_batches",
    "milling_revisions",
    "roles",
    "app_settings",
    "custom_milling_customers",
    "custom_milling_orders",
    "custom_milling_runs",
    "custom_milling_bags",
    "custom_milling_run_orders",
    "custom_milling_byproducts",
    "custom_milling_pickups",
];

/// Non-destructive Phase 2 sync metadata: adds `uuid` (UUIDv7, unique),
/// `mill_id`, `version`, `updated_at`, `deleted_at`, `synced_at` and
/// `origin_device_id` to every synced entity table, backfilling UUIDv7
/// identifiers for all legacy rows. Safe to run repeatedly.
fn migrate_sync_metadata(conn: &Connection) -> AppResult<()> {
    for table in SYNC_ENTITY_TABLES {
        if !column_exists(conn, table, "uuid") {
            conn.execute(
                &format!("ALTER TABLE {table} ADD COLUMN uuid TEXT"),
                [],
            )?;
        }
        if !column_exists(conn, table, "mill_id") {
            conn.execute(
                &format!("ALTER TABLE {table} ADD COLUMN mill_id TEXT NOT NULL DEFAULT ''"),
                [],
            )?;
        }
        if !column_exists(conn, table, "version") {
            conn.execute(
                &format!("ALTER TABLE {table} ADD COLUMN version INTEGER NOT NULL DEFAULT 1"),
                [],
            )?;
        }
        if !column_exists(conn, table, "updated_at") {
            conn.execute(
                &format!("ALTER TABLE {table} ADD COLUMN updated_at TEXT"),
                [],
            )?;
        }
        if !column_exists(conn, table, "deleted_at") {
            conn.execute(
                &format!("ALTER TABLE {table} ADD COLUMN deleted_at TEXT"),
                [],
            )?;
        }
        if !column_exists(conn, table, "synced_at") {
            conn.execute(
                &format!("ALTER TABLE {table} ADD COLUMN synced_at TEXT"),
                [],
            )?;
        }
        if !column_exists(conn, table, "origin_device_id") {
            conn.execute(
                &format!(
                    "ALTER TABLE {table} ADD COLUMN origin_device_id TEXT NOT NULL DEFAULT ''"
                ),
                [],
            )?;
        }

        // Backfill one fresh UUIDv7 per legacy row in creation (rowid) order, so
        // the identifiers stay time-ordered. rowid works for every synced table,
        // including key-value `app_settings`.
        let missing: Vec<i64> = {
            let mut stmt = conn.prepare(&format!(
                "SELECT rowid FROM {table} WHERE uuid IS NULL ORDER BY rowid"
            ))?;
            let rows = stmt.query_map([], |r| r.get::<_, i64>(0))?;
            rows.collect::<Result<Vec<_>, _>>()?
        };
        for rowid in missing {
            conn.execute(
                &format!("UPDATE {table} SET uuid = ?1 WHERE rowid = ?2 AND uuid IS NULL"),
                params![Uuid::now_v7().to_string(), rowid],
            )?;
        }

        // Rows created after this migration get a UUIDv7 automatically, so
        // existing INSERT statements in the commands need no changes.
        conn.execute_batch(&format!(
            "CREATE TRIGGER IF NOT EXISTS trg_{table}_uuid_default
             AFTER INSERT ON {table}
             WHEN NEW.uuid IS NULL
             BEGIN
                 UPDATE {table} SET uuid = lower((
                     SELECT substr(ts, 1, 8) || '-' || substr(ts, 9, 4) || '-7' ||
                            substr(hex(randomblob(2)), 2, 3) || '-' ||
                            substr('89ab', 1 + (abs(random()) % 4), 1) ||
                            substr(hex(randomblob(2)), 2, 3) || '-' || hex(randomblob(6))
                     FROM (SELECT printf('%012x',
                           CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER)) AS ts)
                 )) WHERE rowid = NEW.rowid;
             END;"
        ))?;

        // LWW needs a meaningful updated_at for legacy rows.
        if column_exists(conn, table, "created_at") {
            conn.execute(
                &format!("UPDATE {table} SET updated_at = created_at WHERE updated_at IS NULL"),
                [],
            )?;
        } else {
            conn.execute(
                &format!("UPDATE {table} SET updated_at = ?1 WHERE updated_at IS NULL"),
                params![Local::now().to_rfc3339()],
            )?;
        }

        conn.execute(
            &format!(
                "CREATE UNIQUE INDEX IF NOT EXISTS idx_{table}_uuid ON {table}(uuid) WHERE uuid IS NOT NULL"
            ),
            [],
        )?;
        conn.execute(
            &format!(
                "CREATE INDEX IF NOT EXISTS idx_{table}_mill_id ON {table}(mill_id)"
            ),
            [],
        )?;
    }

    Ok(())
}

/// Phase 2 sync bootstrap tables: device configuration (single authoritative
/// row), transactional outbox of events awaiting Cloud push, and the conflict
/// queue for hybrid-policy disputes awaiting an admin decision.
fn migrate_sync_infrastructure(conn: &Connection) -> AppResult<()> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS device_config (
            id INTEGER PRIMARY KEY CHECK(id = 1),
            mode TEXT NOT NULL DEFAULT 'offline' CHECK(mode IN ('offline', 'online')),
            server_url TEXT NOT NULL DEFAULT '',
            mill_id TEXT NOT NULL DEFAULT '',
            station_code TEXT NOT NULL DEFAULT '',
            device_id TEXT NOT NULL DEFAULT '',
            access_token TEXT,
            refresh_token TEXT,
            last_pulled_cursor INTEGER NOT NULL DEFAULT 0,
            updated_at TEXT NOT NULL DEFAULT ''
        );

        CREATE TABLE IF NOT EXISTS sync_outbox (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            event_id TEXT NOT NULL UNIQUE,
            entity_table TEXT NOT NULL,
            entity_uuid TEXT NOT NULL,
            operation TEXT NOT NULL CHECK(operation IN ('insert', 'update', 'delete')),
            payload_json TEXT NOT NULL,
            retry_count INTEGER NOT NULL DEFAULT 0,
            created_at TEXT NOT NULL,
            pushed_at TEXT
        );

        INSERT OR IGNORE INTO device_config (id) VALUES (1);

        CREATE INDEX IF NOT EXISTS idx_sync_outbox_pending
            ON sync_outbox(created_at) WHERE pushed_at IS NULL;

        CREATE TABLE IF NOT EXISTS sync_conflicts (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            event_id TEXT NOT NULL,
            entity_table TEXT NOT NULL,
            entity_uuid TEXT NOT NULL,
            local_json TEXT NOT NULL,
            incoming_json TEXT NOT NULL,
            reason TEXT NOT NULL,
            status TEXT NOT NULL DEFAULT 'pending' CHECK(status IN ('pending', 'resolved', 'dismissed')),
            resolution TEXT,
            resolved_by TEXT,
            resolved_at TEXT,
            created_at TEXT NOT NULL
        );

        CREATE INDEX IF NOT EXISTS idx_sync_conflicts_pending
            ON sync_conflicts(created_at) WHERE status = 'pending';
        ",
    )?;
    Ok(())
}

/// Phase 2 station-scoped document/queue counters, used only while the device
/// runs in Online Sync mode with a station code. Legacy `doc_sequences` and
/// `queue_sequences` stay untouched so pure-offline numbering is unchanged.
fn migrate_station_sequences(conn: &Connection) -> AppResult<()> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS station_sequences (
            station_code TEXT NOT NULL,
            seq_kind TEXT NOT NULL CHECK(seq_kind IN ('buy', 'sell', 'mill', 'queue')),
            period TEXT NOT NULL,
            last_seq INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY (station_code, seq_kind, period)
        );
        ",
    )?;
    Ok(())
}

/// Widen legacy `weigh_tickets.payment_status` CHECK constraint to allow `'voided'`
/// and backfill any previously voided tickets whose `payment_status` was still `'unpaid'` or `'paid'`.
fn migrate_weigh_tickets_payment_status_check(conn: &Connection) -> AppResult<()> {
    let table_sql: String = conn
        .query_row(
            "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'weigh_tickets'",
            [],
            |r| r.get(0),
        )
        .unwrap_or_default();

    let needs_rebuild = table_sql.contains("payment_status")
        && table_sql.contains("CHECK")
        && !table_sql.contains("payment_status IN ('unpaid', 'paid', 'voided')");

    if needs_rebuild {
        conn.execute_batch("PRAGMA foreign_keys = OFF;")?;
        let rebuild_result = conn.execute_batch(
            "
            BEGIN IMMEDIATE;

            CREATE TABLE weigh_tickets_new (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                ticket_no TEXT NOT NULL UNIQUE,
                queue_code TEXT NOT NULL DEFAULT '',
                transaction_type TEXT NOT NULL CHECK(transaction_type IN ('buy', 'sell')),
                status TEXT NOT NULL CHECK(status IN ('pending_out', 'completed', 'voided')),
                license_plate TEXT NOT NULL,
                company_id INTEGER REFERENCES companies(id),
                company_name_snapshot TEXT NOT NULL,
                product_id INTEGER REFERENCES products(id),
                product_name_snapshot TEXT NOT NULL,
                product_category_snapshot TEXT NOT NULL DEFAULT 'paddy',
                warehouse_id INTEGER REFERENCES warehouses(id),
                warehouse_name_snapshot TEXT NOT NULL DEFAULT '',
                time_in TEXT NOT NULL,
                time_out TEXT,
                weight_deduct_value REAL NOT NULL DEFAULT 0,
                weight_deduct_mode TEXT NOT NULL DEFAULT 'percent' CHECK(weight_deduct_mode IN ('percent', 'kg')),
                unit_price REAL NOT NULL DEFAULT 0,
                price_unit TEXT NOT NULL DEFAULT 'kg' CHECK(price_unit IN ('kg', 'ton')),
                money_deduct_value REAL NOT NULL DEFAULT 0,
                money_deduct_mode TEXT NOT NULL DEFAULT 'flat' CHECK(money_deduct_mode IN ('flat', 'per_ton')),
                weight_in REAL NOT NULL DEFAULT 0,
                weight_out REAL NOT NULL DEFAULT 0,
                net_weight REAL NOT NULL DEFAULT 0,
                weight_deduct_amount REAL NOT NULL DEFAULT 0,
                remaining_weight REAL NOT NULL DEFAULT 0,
                gross_amount REAL NOT NULL DEFAULT 0,
                money_deduct_amount REAL NOT NULL DEFAULT 0,
                net_amount REAL NOT NULL DEFAULT 0,
                remarks TEXT NOT NULL DEFAULT '',
                payment_status TEXT NOT NULL DEFAULT 'unpaid' CHECK(payment_status IN ('unpaid', 'paid', 'voided')),
                payment_method TEXT NOT NULL DEFAULT '',
                payment_reference TEXT NOT NULL DEFAULT '',
                paid_at TEXT,
                paid_by TEXT,
                void_reason TEXT,
                voided_by TEXT,
                voided_at TEXT,
                created_by TEXT NOT NULL,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            INSERT INTO weigh_tickets_new (
                id, ticket_no, queue_code, transaction_type, status, license_plate,
                company_id, company_name_snapshot, product_id, product_name_snapshot, product_category_snapshot,
                warehouse_id, warehouse_name_snapshot, time_in, time_out,
                weight_deduct_value, weight_deduct_mode, unit_price, price_unit,
                money_deduct_value, money_deduct_mode, weight_in, weight_out,
                net_weight, weight_deduct_amount, remaining_weight,
                gross_amount, money_deduct_amount, net_amount, remarks,
                payment_status, payment_method, payment_reference, paid_at, paid_by,
                void_reason, voided_by, voided_at, created_by, created_at, updated_at
            )
            SELECT
                id, ticket_no, queue_code, transaction_type, status, license_plate,
                company_id, company_name_snapshot, product_id, product_name_snapshot, product_category_snapshot,
                warehouse_id, warehouse_name_snapshot, time_in, time_out,
                weight_deduct_value, weight_deduct_mode, unit_price, price_unit,
                money_deduct_value, money_deduct_mode, weight_in, weight_out,
                net_weight, weight_deduct_amount, remaining_weight,
                gross_amount, money_deduct_amount, net_amount, remarks,
                CASE WHEN status = 'voided' THEN 'voided' ELSE payment_status END,
                payment_method, payment_reference, paid_at, paid_by,
                void_reason, voided_by, voided_at, created_by, created_at, updated_at
            FROM weigh_tickets;

            DROP TABLE weigh_tickets;
            ALTER TABLE weigh_tickets_new RENAME TO weigh_tickets;

            CREATE INDEX IF NOT EXISTS idx_tickets_status ON weigh_tickets(status);
            CREATE INDEX IF NOT EXISTS idx_tickets_type_date ON weigh_tickets(transaction_type, created_at);
            CREATE INDEX IF NOT EXISTS idx_tickets_created_at ON weigh_tickets(created_at DESC);
            CREATE INDEX IF NOT EXISTS idx_tickets_plate ON weigh_tickets(license_plate);
            CREATE INDEX IF NOT EXISTS idx_tickets_queue_code ON weigh_tickets(queue_code);

            COMMIT;
            ",
        );

        if rebuild_result.is_err() {
            let _ = conn.execute_batch("ROLLBACK;");
        }
        let _ = conn.execute_batch("PRAGMA foreign_keys = ON;");
        rebuild_result?;
    }

    conn.execute(
        "UPDATE weigh_tickets SET payment_status = 'voided' WHERE status = 'voided' AND payment_status != 'voided'",
        [],
    )?;

    if !column_exists(conn, "milling_batches", "run_id") {
        conn.execute(
            "ALTER TABLE milling_batches ADD COLUMN run_id INTEGER REFERENCES custom_milling_runs(id)",
            [],
        )?;
    }
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_milling_batches_run_id ON milling_batches(run_id)",
        [],
    )?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_legacy_weigh_tickets_payment_status_migration() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "
            PRAGMA foreign_keys = ON;
            CREATE TABLE weigh_tickets (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                ticket_no TEXT NOT NULL UNIQUE,
                queue_code TEXT NOT NULL DEFAULT '',
                transaction_type TEXT NOT NULL CHECK(transaction_type IN ('buy', 'sell')),
                status TEXT NOT NULL CHECK(status IN ('pending_out', 'completed', 'voided')),
                license_plate TEXT NOT NULL,
                company_id INTEGER,
                company_name_snapshot TEXT NOT NULL,
                product_id INTEGER,
                product_name_snapshot TEXT NOT NULL,
                product_category_snapshot TEXT NOT NULL DEFAULT 'paddy',
                warehouse_id INTEGER,
                warehouse_name_snapshot TEXT NOT NULL DEFAULT '',
                time_in TEXT NOT NULL,
                time_out TEXT,
                weight_deduct_value REAL NOT NULL DEFAULT 0,
                weight_deduct_mode TEXT NOT NULL DEFAULT 'percent',
                unit_price REAL NOT NULL DEFAULT 0,
                price_unit TEXT NOT NULL DEFAULT 'kg',
                money_deduct_value REAL NOT NULL DEFAULT 0,
                money_deduct_mode TEXT NOT NULL DEFAULT 'flat',
                weight_in REAL NOT NULL DEFAULT 0,
                weight_out REAL NOT NULL DEFAULT 0,
                net_weight REAL NOT NULL DEFAULT 0,
                weight_deduct_amount REAL NOT NULL DEFAULT 0,
                remaining_weight REAL NOT NULL DEFAULT 0,
                gross_amount REAL NOT NULL DEFAULT 0,
                money_deduct_amount REAL NOT NULL DEFAULT 0,
                net_amount REAL NOT NULL DEFAULT 0,
                remarks TEXT NOT NULL DEFAULT '',
                payment_status TEXT NOT NULL DEFAULT 'unpaid' CHECK(payment_status IN ('unpaid', 'paid')),
                payment_method TEXT NOT NULL DEFAULT '',
                payment_reference TEXT NOT NULL DEFAULT '',
                paid_at TEXT,
                paid_by TEXT,
                void_reason TEXT,
                voided_by TEXT,
                voided_at TEXT,
                created_by TEXT NOT NULL,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            INSERT INTO weigh_tickets (
                ticket_no, transaction_type, status, license_plate,
                company_name_snapshot, product_name_snapshot, time_in,
                payment_status, created_by, created_at, updated_at
            ) VALUES (
                'BUY-256912-0001', 'buy', 'voided', '80-1234',
                'ชาวนา', 'ข้าวเปลือก', '2026-12-01T08:00:00+07:00',
                'paid', 'admin', '2026-12-01T08:00:00+07:00', '2026-12-01T08:00:00+07:00'
            );
            ",
        )
        .unwrap();

        run_migrations(&conn).unwrap();

        let ps: String = conn
            .query_row(
                "SELECT payment_status FROM weigh_tickets WHERE ticket_no = 'BUY-256912-0001'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(ps, "voided");

        // Running migrations again should be a safe no-op
        run_migrations(&conn).unwrap();
    }

    #[test]
    fn test_sync_metadata_columns_and_uuid_backfill() {
        let conn = Connection::open_in_memory().unwrap();
        run_migrations(&conn).unwrap();

        conn.execute(
            "INSERT INTO companies (code, name, created_at) VALUES ('C001', 'ทดสอบ', '2026-12-01T00:00:00+07:00')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO warehouses (code, name, created_at) VALUES ('WH01', 'โกดังหลัก', '2026-12-01T00:00:00+07:00')",
            [],
        )
        .unwrap();

        for table in SYNC_ENTITY_TABLES {
            let uuid_count: i64 = conn
                .query_row(
                    &format!("SELECT COUNT(*) FROM {table} WHERE uuid IS NULL"),
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(uuid_count, 0, "{table}: every row must have a uuid");

            let invalid_uuids: i64 = conn
                .query_row(
                    &format!(
                        "SELECT COUNT(*) FROM {table} WHERE uuid IS NOT NULL AND uuid NOT IN (SELECT uuid FROM {table})"
                    ),
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(invalid_uuids, 0);
        }

        let mill_id: String = conn
            .query_row("SELECT mill_id FROM companies WHERE code = 'C001'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(mill_id, "");
        let version: i64 = conn
            .query_row(
                "SELECT version FROM warehouses WHERE code = 'WH01'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(version, 1);

        // Re-running must stay idempotent and keep UUIDs stable.
        let uuid_before: String = conn
            .query_row("SELECT uuid FROM companies WHERE code = 'C001'", [], |r| {
                r.get(0)
            })
            .unwrap();
        run_migrations(&conn).unwrap();
        let uuid_after: String = conn
            .query_row("SELECT uuid FROM companies WHERE code = 'C001'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(uuid_before, uuid_after);

        // UUIDv7 format check (36 chars, version nibble '7').
        assert_eq!(uuid_after.len(), 36);
        assert_eq!(uuid_after.as_bytes()[14], b'7');
    }

    #[test]
    fn test_sync_infrastructure_tables() {
        let conn = Connection::open_in_memory().unwrap();
        run_migrations(&conn).unwrap();

        let mode: String = conn
            .query_row("SELECT mode FROM device_config WHERE id = 1", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(mode, "offline");
        let cursor: i64 = conn
            .query_row(
                "SELECT last_pulled_cursor FROM device_config WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(cursor, 0);

        conn.execute(
            "INSERT INTO sync_outbox (event_id, entity_table, entity_uuid, operation, payload_json, created_at)
             VALUES ('ev-1', 'weigh_tickets', 'u-1', 'insert', '{}', '2026-12-01T00:00:00+07:00')",
            [],
        )
        .unwrap();
        let pending: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sync_outbox WHERE pushed_at IS NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(pending, 1);

        conn.execute(
            "INSERT INTO sync_conflicts (event_id, entity_table, entity_uuid, local_json, incoming_json, reason, created_at)
             VALUES ('ev-1', 'weigh_tickets', 'u-1', '{}', '{}', 'test', '2026-12-01T00:00:00+07:00')",
            [],
        )
        .unwrap();
        let conflicts: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sync_conflicts WHERE status = 'pending'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(conflicts, 1);
    }

    #[test]
    fn test_station_sequences_table() {
        let conn = Connection::open_in_memory().unwrap();
        run_migrations(&conn).unwrap();

        conn.execute(
            "INSERT INTO station_sequences (station_code, seq_kind, period, last_seq)
             VALUES ('S1', 'buy', '256912', 3)",
            [],
        )
        .unwrap();

        let last: i64 = conn
            .query_row(
                "SELECT last_seq FROM station_sequences WHERE station_code = 'S1' AND seq_kind = 'buy' AND period = '256912'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(last, 3);

        // Legacy sequence tables must be untouched by station numbering.
        conn.execute(
            "INSERT INTO doc_sequences (transaction_type, year_month, last_seq)
             VALUES ('buy', '256912', 7)",
            [],
        )
        .unwrap();
        let legacy: i64 = conn
            .query_row(
                "SELECT last_seq FROM doc_sequences WHERE transaction_type = 'buy' AND year_month = '256912'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(legacy, 7);
    }

    #[test]
    fn test_custom_milling_tables_and_custody_warehouse_migration() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        run_migrations(&conn).unwrap();
        // Re-running migrations must remain idempotent.
        run_migrations(&conn).unwrap();

        for table in [
            "custom_milling_customers",
            "custom_milling_orders",
            "custom_milling_runs",
            "custom_milling_bags",
            "custom_milling_run_orders",
            "custom_milling_byproducts",
            "custom_milling_pickups",
        ] {
            assert!(column_exists(&conn, table, "uuid"), "{table}.uuid missing");
            assert!(
                column_exists(&conn, table, "mill_id"),
                "{table}.mill_id missing"
            );
            assert!(
                column_exists(&conn, table, "version"),
                "{table}.version missing"
            );
            assert!(
                column_exists(&conn, table, "updated_at"),
                "{table}.updated_at missing"
            );
        }

        // Default Custody Warehouse is seeded once.
        let (code, name, kind): (String, String, String) = conn
            .query_row(
                "SELECT code, name, warehouse_kind FROM warehouses WHERE warehouse_kind = 'custody'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(code, "CUSTODY");
        assert_eq!(name, "คลังรับฝากสีข้าว");
        assert_eq!(kind, "custody");

        let custody_total: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM warehouses WHERE warehouse_kind = 'custody'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(custody_total, 1);

        // PRAGMA foreign_key_check must return 0 violations.
        let mut fk_stmt = conn.prepare("PRAGMA foreign_key_check").unwrap();
        let fk_violations: Vec<String> = fk_stmt
            .query_map([], |r| r.get::<_, String>(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert!(
            fk_violations.is_empty(),
            "foreign_key_check failed: {fk_violations:?}"
        );
    }

    #[test]
    fn test_legacy_v2_db_upgrades_cleanly_to_custom_milling() {
        let conn = Connection::open_in_memory().unwrap();
        // Simulate a v2.0.0 warehouses table without warehouse_kind
        conn.execute_batch(
            "CREATE TABLE warehouses (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                code TEXT NOT NULL UNIQUE,
                name TEXT NOT NULL,
                location TEXT NOT NULL DEFAULT '',
                capacity_tons REAL NOT NULL DEFAULT 0,
                is_active INTEGER NOT NULL DEFAULT 1,
                created_at TEXT NOT NULL
            );
            INSERT INTO warehouses (code, name, location, capacity_tons, is_active, created_at)
            VALUES ('WH01', 'โกดังหลัก', 'โซน A', 500, 1, '2026-01-01T08:00:00+07:00');",
        )
        .unwrap();

        run_migrations(&conn).unwrap();

        let wh01_kind: String = conn
            .query_row(
                "SELECT warehouse_kind FROM warehouses WHERE code = 'WH01'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(wh01_kind, "mill");

        let custody_exists: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM warehouses WHERE code = 'CUSTODY' AND warehouse_kind = 'custody'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(custody_exists, 1);
    }
}
