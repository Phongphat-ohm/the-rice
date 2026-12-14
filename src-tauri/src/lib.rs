#![recursion_limit = "256"]

pub mod commands;
pub mod db;
pub mod domain;
pub mod error;
pub mod security;
pub mod state;
pub mod sync;

use tauri::Manager;

use crate::commands::{
    auth_cmd, custom_milling_cmd, master_cmd, milling_cmd, report_cmd, role_cmd, setup_cmd,
    sync_cmd, system_cmd, ticket_cmd, warehouse_cmd,
};
use crate::db::{ensure_daily_backup, open_connection, resolve_data_dir, AppPaths};
use crate::state::AppState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let base_dir = app
                .path()
                .app_local_data_dir()
                .expect("Failed to resolve OS app_local_data_dir");
            let data_dir = resolve_data_dir(base_dir, cfg!(debug_assertions));
            let paths = AppPaths::initialize(data_dir)
                .expect("Failed to initialize application data directories");
            let conn = open_connection(&paths.db_path)
                .expect("Failed to open SQLite database");

            let bg_db_path = paths.db_path.clone();
            let bg_backups_dir = paths.backups_dir.clone();
            std::thread::spawn(move || {
                if let Ok(bg_conn) = open_connection(&bg_db_path) {
                    let _ = ensure_daily_backup(&bg_conn, &bg_backups_dir);
                }
            });

            let state = AppState::new(conn, paths.clone());
            crate::sync::worker::spawn_sync_worker(
                app.handle().clone(),
                paths.db_path.clone(),
                paths.logs_dir.clone(),
                state.sync_notify.clone(),
                state.sync_status.clone(),
            );
            app.manage(state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            setup_cmd::get_setup_status,
            setup_cmd::complete_initial_setup,
            setup_cmd::complete_online_initial_setup,
            auth_cmd::login,
            auth_cmd::logout,
            auth_cmd::get_current_user,
            auth_cmd::change_password,
            auth_cmd::list_users,
            auth_cmd::create_user,
            auth_cmd::update_user,
            auth_cmd::update_user_status,
            auth_cmd::reset_user_password,
            role_cmd::list_permissions,
            role_cmd::list_roles,
            role_cmd::create_role,
            role_cmd::update_role,
            role_cmd::delete_role,
            master_cmd::list_companies,
            master_cmd::upsert_company,
            master_cmd::list_products,
            master_cmd::upsert_product,
            warehouse_cmd::list_warehouses,
            warehouse_cmd::upsert_warehouse,
            warehouse_cmd::get_warehouse_stock_summary,
            warehouse_cmd::list_stock_movements,
            warehouse_cmd::adjust_stock,
            warehouse_cmd::transfer_stock,
            milling_cmd::start_milling_batch,
            milling_cmd::complete_milling_batch,
            milling_cmd::edit_milling_batch,
            milling_cmd::list_milling_batches,
            milling_cmd::get_milling_batch,
            milling_cmd::void_milling_batch,
            ticket_cmd::save_pending_ticket,
            ticket_cmd::complete_ticket,
            ticket_cmd::list_pending_tickets,
            ticket_cmd::list_tickets,
            ticket_cmd::get_ticket,
            ticket_cmd::find_pending_by_code,
            ticket_cmd::find_completed_by_code,
            ticket_cmd::mark_ticket_paid,
            ticket_cmd::void_ticket,
            report_cmd::get_dashboard_summary,
            report_cmd::get_report_summary,
            system_cmd::get_public_branding,
            system_cmd::get_settings,
            system_cmd::update_settings,
            system_cmd::list_audit_logs,
            system_cmd::list_error_logs,
            system_cmd::create_backup,
            system_cmd::list_backups,
            system_cmd::restore_backup,
            system_cmd::read_scale_status,
            system_cmd::save_export_file,
            system_cmd::open_file_in_os,
            system_cmd::reset_system,
            sync_cmd::get_sync_config,
            sync_cmd::get_sync_status,
            sync_cmd::get_public_sync_status,
            sync_cmd::configure_online_sync,
            sync_cmd::switch_to_offline_mode,
            sync_cmd::trigger_sync_now,
            sync_cmd::list_sync_conflicts,
            sync_cmd::resolve_sync_conflict,
            sync_cmd::resync_from_cloud,
            sync_cmd::migration_preflight,
            sync_cmd::migration_upload,
            sync_cmd::migration_verify_parity,
            sync_cmd::migration_finalize_online,
            custom_milling_cmd::search_cm_customers,
            custom_milling_cmd::create_cm_order,
            custom_milling_cmd::list_cm_orders,
            custom_milling_cmd::get_cm_order,
            custom_milling_cmd::get_cm_order_by_qr,
            custom_milling_cmd::list_cm_runs,
            custom_milling_cmd::create_cm_run,
            custom_milling_cmd::get_cm_run,
            custom_milling_cmd::scan_cm_bag,
            custom_milling_cmd::complete_cm_run_order,
            custom_milling_cmd::close_cm_run,
            custom_milling_cmd::record_cm_pickup,
            custom_milling_cmd::void_cm_order,
            custom_milling_cmd::void_cm_run,
            custom_milling_cmd::get_cm_reports,
        ])
        .run(tauri::generate_context!())
        .expect("error while running The Rice application");
}
