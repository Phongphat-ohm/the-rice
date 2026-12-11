use chrono::Local;
use rusqlite::{params, Connection};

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
}
