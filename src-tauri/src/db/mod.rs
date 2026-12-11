pub mod migrations;

use chrono::{Datelike, Local};
use rusqlite::{backup::Backup, params, Connection, Transaction, TransactionBehavior};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::error::{AppError, AppResult};
use crate::security::auth::SessionUser;

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub db_path: PathBuf,
    pub backups_dir: PathBuf,
    pub exports_dir: PathBuf,
    pub logs_dir: PathBuf,
}

impl AppPaths {
    pub fn initialize(base_dir: PathBuf) -> AppResult<Self> {
        let db_dir = base_dir.join("db");
        let backups_dir = base_dir.join("backups");
        let exports_dir = base_dir.join("exports");
        let logs_dir = base_dir.join("logs");

        fs::create_dir_all(&db_dir)?;
        fs::create_dir_all(&backups_dir)?;
        fs::create_dir_all(&exports_dir)?;
        fs::create_dir_all(&logs_dir)?;

        let db_path = db_dir.join("therice.db");
        Ok(Self {
            data_dir: base_dir,
            db_path,
            backups_dir,
            exports_dir,
            logs_dir,
        })
    }
}

pub fn open_connection(db_path: &Path) -> AppResult<Connection> {
    let conn = Connection::open(db_path)?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    conn.busy_timeout(Duration::from_secs(5))?;
    migrations::run_migrations(&conn)?;
    Ok(conn)
}

/// Persist error to both `logs/error.log` (append-only file) and SQLite `error_logs` table.
pub fn record_error_log(
    conn: &Connection,
    logs_dir: &Path,
    operation: &str,
    username: &str,
    error_message: &str,
    context: &str,
) {
    let now = Local::now().to_rfc3339();

    // Write to disk first so logs survive DB locks or rollbacks.
    let log_file = logs_dir.join("error.log");
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&log_file) {
        let _ = writeln!(
            f,
            "[{}] [user={}] [op={}] {} | ctx={}",
            now, username, operation, error_message, context
        );
    }

    let _ = conn.execute(
        "INSERT INTO error_logs (operation, username, error_message, context, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![operation, username, error_message, context, now],
    );
}

/// Run an IMMEDIATE SQLite transaction that commits on Ok or rolls back on Err.
/// Errors are logged to both `error_logs` and `logs/error.log`.
pub fn with_transaction<T, F>(
    conn: &mut Connection,
    logs_dir: &Path,
    operation: &str,
    username: &str,
    f: F,
) -> AppResult<T>
where
    F: FnOnce(&Transaction<'_>) -> AppResult<T>,
{
    let outcome: Result<T, (AppError, &'static str)> = {
        match conn.transaction_with_behavior(TransactionBehavior::Immediate) {
            Err(e) => Err((AppError::Database(e), "begin_transaction_failed")),
            Ok(tx) => match f(&tx) {
                Ok(val) => match tx.commit() {
                    Ok(()) => Ok(val),
                    Err(e) => Err((AppError::Database(e), "commit_failed")),
                },
                Err(err) => {
                    let _ = tx.rollback();
                    Err((err, "rolled_back"))
                }
            },
        }
    };

    match outcome {
        Ok(val) => Ok(val),
        Err((err, ctx)) => {
            record_error_log(conn, logs_dir, operation, username, &err.to_string(), ctx);
            Err(err)
        }
    }
}

/// Generate atomic Thai Buddhist Year-Month running number e.g. BUY-256912-0001
pub fn next_ticket_number(conn: &Connection, transaction_type: &str) -> AppResult<String> {
    let now = Local::now();
    let thai_year = now.year() + 543;
    let year_month = format!("{:04}{:02}", thai_year, now.month());

    let (prefix_key, default_prefix) = match transaction_type {
        "sell" => ("sell_prefix", "SELL"),
        "mill" => ("mill_prefix", "MILL"),
        _ => ("buy_prefix", "BUY"),
    };

    let prefix: String = conn
        .query_row(
            "SELECT value FROM app_settings WHERE key = ?1",
            params![prefix_key],
            |row| row.get(0),
        )
        .unwrap_or_else(|_| default_prefix.to_string());

    conn.execute(
        "INSERT INTO doc_sequences (transaction_type, year_month, last_seq)
         VALUES (?1, ?2, 1)
         ON CONFLICT(transaction_type, year_month)
         DO UPDATE SET last_seq = last_seq + 1",
        params![transaction_type, year_month],
    )?;

    let seq: i64 = conn.query_row(
        "SELECT last_seq FROM doc_sequences WHERE transaction_type = ?1 AND year_month = ?2",
        params![transaction_type, year_month],
        |row| row.get(0),
    )?;

    Ok(format!("{}-{}-{:04}", prefix.trim(), year_month, seq))
}

/// Generate daily short queue code e.g. Q001, Q002, ...
pub fn next_queue_code(conn: &Connection) -> AppResult<String> {
    let today = Local::now().format("%Y-%m-%d").to_string();
    conn.execute(
        "INSERT INTO queue_sequences (queue_date, last_seq)
         VALUES (?1, 1)
         ON CONFLICT(queue_date)
         DO UPDATE SET last_seq = last_seq + 1",
        params![today],
    )?;
    let seq: i64 = conn.query_row(
        "SELECT last_seq FROM queue_sequences WHERE queue_date = ?1",
        params![today],
        |row| row.get(0),
    )?;
    Ok(format!("Q{:03}", seq))
}

pub fn write_audit_log(
    conn: &Connection,
    user: &SessionUser,
    action: &str,
    entity_type: &str,
    entity_id: &str,
    before_json: Option<String>,
    after_json: Option<String>,
) -> AppResult<()> {
    let now = Local::now().to_rfc3339();
    conn.execute(
        "INSERT INTO audit_logs (user_id, username, action, entity_type, entity_id, before_json, after_json, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            user.id,
            user.username,
            action,
            entity_type,
            entity_id,
            before_json,
            after_json,
            now
        ],
    )?;
    Ok(())
}

/// Safe online SQLite backup using SQLite Backup API (safe even with active WAL).
pub fn perform_online_backup(src_conn: &Connection, dest_path: &Path) -> AppResult<()> {
    if let Some(parent) = dest_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut dst_conn = Connection::open(dest_path)?;
    let backup = Backup::new(src_conn, &mut dst_conn)?;
    backup.run_to_completion(100, Duration::from_millis(10), None)?;
    Ok(())
}

pub fn ensure_daily_backup(conn: &Connection, backups_dir: &Path) -> AppResult<Option<PathBuf>> {
    let today_prefix = format!("therice_auto_{}", Local::now().format("%Y%m%d"));
    let already_exists = fs::read_dir(backups_dir)?
        .filter_map(|e| e.ok())
        .any(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with(&today_prefix)
        });

    if already_exists {
        return Ok(None);
    }

    let filename = format!("{}_{}.db", today_prefix, Local::now().format("%H%M%S"));
    let dest = backups_dir.join(filename);
    perform_online_backup(conn, &dest)?;
    Ok(Some(dest))
}

pub use the_rice_core::validation::{parse_date_exclusive_upper_bound, parse_date_lower_bound};

/// Validate backup file is a readable SQLite DB containing core tables before restoring.
pub fn validate_backup_file(path: &Path) -> AppResult<()> {
    if !path.exists() {
        return Err(AppError::NotFound("ไม่พบไฟล์สำรองที่เลือก".into()));
    }
    let check_conn = Connection::open(path)?;
    let count: i64 = check_conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('users', 'weigh_tickets', 'products', 'companies')",
        [],
        |row| row.get(0),
    )?;
    if count < 4 {
        return Err(AppError::Validation(
            "ไฟล์ที่เลือกไม่ใช่ฐานข้อมูลที่ถูกต้องของโปรแกรม The Rice".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;

    #[test]
    fn test_migrations_sequence_and_backup() {
        let tmp = env::temp_dir().join(format!(
            "therice_test_{}",
            Local::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let paths = AppPaths::initialize(tmp.clone()).unwrap();
        let conn = open_connection(&paths.db_path).unwrap();

        let n1 = next_ticket_number(&conn, "buy").unwrap();
        let n2 = next_ticket_number(&conn, "buy").unwrap();
        let s1 = next_ticket_number(&conn, "sell").unwrap();

        assert!(n1.starts_with("BUY-"));
        assert!(n1.ends_with("-0001"));
        assert!(n2.ends_with("-0002"));
        assert!(s1.starts_with("SELL-"));
        assert!(s1.ends_with("-0001"));

        let backup_file = paths.backups_dir.join("test_backup.db");
        perform_online_backup(&conn, &backup_file).unwrap();
        validate_backup_file(&backup_file).unwrap();

        drop(conn);
        let _ = fs::remove_dir_all(tmp);
    }

    #[test]
    fn test_transaction_rollback_and_error_logging() {
        let tmp = env::temp_dir().join(format!(
            "therice_tx_test_{}",
            Local::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let paths = AppPaths::initialize(tmp.clone()).unwrap();
        let mut conn = open_connection(&paths.db_path).unwrap();

        let result: AppResult<()> = with_transaction(
            &mut conn,
            &paths.logs_dir,
            "TEST_ROLLBACK_OP",
            "tester",
            |tx| {
                tx.execute(
                    "INSERT INTO warehouses (code, name, location, capacity_tons, is_active, created_at)
                     VALUES ('WH99', 'Should Rollback', '', 100, 1, '2026-01-01')",
                    [],
                )?;
                Err(AppError::Internal("simulated mid-transaction failure".into()))
            },
        );

        assert!(result.is_err());

        let wh_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM warehouses WHERE code = 'WH99'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(wh_count, 0);

        let err_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM error_logs WHERE operation = 'TEST_ROLLBACK_OP'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(err_count, 1);

        let log_contents = fs::read_to_string(paths.logs_dir.join("error.log")).unwrap();
        assert!(log_contents.contains("TEST_ROLLBACK_OP"));
        assert!(log_contents.contains("simulated mid-transaction failure"));

        drop(conn);
        let _ = fs::remove_dir_all(tmp);
    }

    #[test]
    fn test_date_range_bounds() {
        assert_eq!(parse_date_lower_bound("2026-12-31").unwrap(), "2026-12-31");
        assert_eq!(
            parse_date_exclusive_upper_bound("2026-12-31").unwrap(),
            "2027-01-01"
        );
        assert!(parse_date_lower_bound("31-12-2026").is_err());
        assert!(parse_date_exclusive_upper_bound("not-a-date").is_err());
    }
}
