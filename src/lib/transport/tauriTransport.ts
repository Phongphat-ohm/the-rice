import { invoke } from "@tauri-apps/api/core";
import type {
  AppSettings,
  AuditLogEntry,
  BackupFileInfo,
  Company,
  CompleteMillingBatchRequest,
  ConfigureOnlineSyncRequest,
  CreateRoleRequest,
  CreateUserRequest,
  DashboardSummary,
  DeviceConfig,
  EditMillingBatchRequest,
  ErrorLogEntry,
  MillingBatch,
  MigrationUploadRequest,
  MigrationUploadResult,
  OnlineInitialSetupRequest,
  OnlineInitialSetupResult,
  ParityComparisonResult,
  PermissionDef,
  PreflightReport,
  Product,
  PublicBranding,
  ReportSummary,
  ResolveConflictRequest,
  ResyncResult,
  RoleInfo,
  SessionUser,
  SetupStatus,
  StartMillingBatchRequest,
  StockMovement,
  SyncConflict,
  SyncStatus,
  UpdateRoleRequest,
  UpdateUserRequest,
  UserInfo,
  Warehouse,
  WarehouseStockRow,
  WeighTicket,
} from "../../types/models";
import type { ApiTransport } from "./types";

export function createTauriTransport(): ApiTransport {
  return {
    getSetupStatus: () => invoke<SetupStatus>("get_setup_status"),
    completeInitialSetup: (req) => invoke<SessionUser>("complete_initial_setup", { req }),
    completeOnlineInitialSetup: (req: OnlineInitialSetupRequest) =>
      invoke<OnlineInitialSetupResult>("complete_online_initial_setup", { req }),

    login: (username, password) =>
      invoke<SessionUser>("login", { req: { username, password } }),
    logout: () => invoke<void>("logout"),
    getCurrentUser: () => invoke<SessionUser | null>("get_current_user"),
    changePassword: (current_password, new_password) =>
      invoke<SessionUser>("change_password", {
        req: { current_password, new_password },
      }),
    listUsers: () => invoke<UserInfo[]>("list_users"),
    createUser: (req: CreateUserRequest) =>
      invoke<UserInfo>("create_user", {
        req: { ...req, overrides: req.overrides ?? [] },
      }),
    updateUser: (req: UpdateUserRequest) => invoke<UserInfo>("update_user", { req }),
    updateUserStatus: (user_id, is_active) =>
      invoke<void>("update_user_status", { userId: user_id, isActive: is_active }),
    resetUserPassword: (user_id, new_password) =>
      invoke<void>("reset_user_password", {
        userId: user_id,
        newPassword: new_password,
      }),

    listPermissions: () => invoke<PermissionDef[]>("list_permissions"),
    listRoles: () => invoke<RoleInfo[]>("list_roles"),
    createRole: (req: CreateRoleRequest) => invoke<RoleInfo>("create_role", { req }),
    updateRole: (req: UpdateRoleRequest) => invoke<RoleInfo>("update_role", { req }),
    deleteRole: (role_id) => invoke<void>("delete_role", { roleId: role_id }),

    listCompanies: (active_only = false) =>
      invoke<Company[]>("list_companies", { activeOnly: active_only }),
    upsertCompany: (req) =>
      invoke<Company>("upsert_company", { req: { ...req, id: req.id ?? null } }),
    listProducts: (active_only = false) =>
      invoke<Product[]>("list_products", { activeOnly: active_only }),
    upsertProduct: (req) =>
      invoke<Product>("upsert_product", { req: { ...req, id: req.id ?? null } }),

    listWarehouses: (active_only = false) =>
      invoke<Warehouse[]>("list_warehouses", { activeOnly: active_only }),
    upsertWarehouse: (req) =>
      invoke<Warehouse>("upsert_warehouse", { req: { ...req, id: req.id ?? null } }),
    getWarehouseStockSummary: (warehouse_id = null) =>
      invoke<WarehouseStockRow[]>("get_warehouse_stock_summary", {
        warehouseId: warehouse_id ?? null,
      }),
    listStockMovements: (warehouse_id = null, limit = 300) =>
      invoke<StockMovement[]>("list_stock_movements", {
        warehouseId: warehouse_id ?? null,
        limit,
      }),
    adjustStock: (req) => invoke<void>("adjust_stock", { req }),
    transferStock: (req) => invoke<void>("transfer_stock", { req }),

    startMillingBatch: (req: StartMillingBatchRequest) =>
      invoke<MillingBatch>("start_milling_batch", { req }),
    completeMillingBatch: (req: CompleteMillingBatchRequest) =>
      invoke<MillingBatch>("complete_milling_batch", { req }),
    editMillingBatch: (req: EditMillingBatchRequest) =>
      invoke<MillingBatch>("edit_milling_batch", { req }),
    listMillingBatches: (filter) =>
      invoke<MillingBatch[]>("list_milling_batches", { filter: filter ?? {} }),
    getMillingBatch: (batch_id) =>
      invoke<MillingBatch>("get_milling_batch", { batchId: batch_id }),
    voidMillingBatch: (batch_id, reason) =>
      invoke<MillingBatch>("void_milling_batch", { batchId: batch_id, reason }),

    savePendingTicket: (req) => invoke<WeighTicket>("save_pending_ticket", { req }),
    completeTicket: (req) => invoke<WeighTicket>("complete_ticket", { req }),
    listPendingTickets: (transaction_type = null) =>
      invoke<WeighTicket[]>("list_pending_tickets", {
        transactionType: transaction_type ?? null,
      }),
    listTickets: (filter) => invoke<WeighTicket[]>("list_tickets", { filter }),
    getTicket: (ticket_id) => invoke<WeighTicket>("get_ticket", { ticketId: ticket_id }),
    findPendingByCode: (code, transaction_type = null) =>
      invoke<WeighTicket>("find_pending_by_code", {
        code,
        transactionType: transaction_type ?? null,
      }),
    findCompletedByCode: (code) =>
      invoke<WeighTicket>("find_completed_by_code", { code }),
    markTicketPaid: (req) => invoke<WeighTicket>("mark_ticket_paid", { req }),
    voidTicket: (ticket_id, reason, confirm_paid_void = false) =>
      invoke<WeighTicket>("void_ticket", {
        ticketId: ticket_id,
        reason,
        confirmPaidVoid: confirm_paid_void,
      }),

    getDashboardSummary: () => invoke<DashboardSummary>("get_dashboard_summary"),
    getReportSummary: (filter) => invoke<ReportSummary>("get_report_summary", { filter }),

    getPublicBranding: () => invoke<PublicBranding>("get_public_branding"),
    getSettings: () => invoke<AppSettings>("get_settings"),
    updateSettings: (req) => invoke<AppSettings>("update_settings", { req }),
    listAuditLogs: (limit = 200) => invoke<AuditLogEntry[]>("list_audit_logs", { limit }),
    listErrorLogs: (limit = 200) => invoke<ErrorLogEntry[]>("list_error_logs", { limit }),
    createBackup: () => invoke<BackupFileInfo>("create_backup"),
    listBackups: () => invoke<BackupFileInfo[]>("list_backups"),
    restoreBackup: (backup_path) =>
      invoke<string>("restore_backup", { backupPath: backup_path }),
    saveExportFile: (filename, bytes) =>
      invoke<string>("save_export_file", { filename, bytes }),
    openFileInOs: (path) => invoke<void>("open_file_in_os", { path }),
    resetSystem: (mode, admin_password) =>
      invoke<string>("reset_system", { mode, adminPassword: admin_password }),

    getSyncConfig: () => invoke<DeviceConfig>("get_sync_config"),
    getSyncStatus: () => invoke<SyncStatus>("get_sync_status"),
    configureOnlineSync: (req: ConfigureOnlineSyncRequest) =>
      invoke<DeviceConfig>("configure_online_sync", { req }),
    switchToOfflineMode: () => invoke<DeviceConfig>("switch_to_offline_mode"),
    triggerSyncNow: () => invoke<SyncStatus>("trigger_sync_now"),
    listSyncConflicts: (status) =>
      invoke<SyncConflict[]>("list_sync_conflicts", { status: status ?? null }),
    resolveSyncConflict: (req: ResolveConflictRequest) =>
      invoke<void>("resolve_sync_conflict", { req }),
    resyncFromCloud: () => invoke<ResyncResult>("resync_from_cloud"),

    migrationPreflight: () => invoke<PreflightReport>("migration_preflight"),
    migrationUpload: (req: MigrationUploadRequest) =>
      invoke<MigrationUploadResult>("migration_upload", { req }),
    migrationVerifyParity: () =>
      invoke<ParityComparisonResult>("migration_verify_parity"),
    migrationFinalizeOnline: (latest_seq) =>
      invoke<DeviceConfig>("migration_finalize_online", { latestSeq: latest_seq }),
  };
}
