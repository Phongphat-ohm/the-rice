use rusqlite::Connection;

use crate::error::AppResult;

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
        CREATE INDEX IF NOT EXISTS idx_tickets_plate ON weigh_tickets(license_plate);
        CREATE INDEX IF NOT EXISTS idx_stock_wh_prod ON stock_movements(warehouse_id, product_name_snapshot);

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

    Ok(())
}
