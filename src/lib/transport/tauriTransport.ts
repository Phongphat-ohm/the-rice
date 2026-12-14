import { invoke } from "@tauri-apps/api/core";
import { maskPhonePdpa } from "../customMillingCalc";
import type {
  AppSettings,
  AuditLogEntry,
  BackupFileInfo,
  CloseCmRunRequest,
  CmCustomer,
  CmOrder,
  CmReportSummary,
  CmRun,
  Company,
  CompleteMillingBatchRequest,
  ConfigureOnlineSyncRequest,
  CreateCmOrderRequest,
  CreateRoleRequest,
  CreateUserRequest,
  DashboardSummary,
  DeviceConfig,
  EditMillingBatchRequest,
  ErrorLogEntry,
  ListCmOrdersFilter,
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
  PublicCmStatus,
  RecordCmPickupRequest,
  ReportSummary,
  ResolveConflictRequest,
  ResyncResult,
  RoleInfo,
  ScanCmBagResponse,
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

    listWarehouses: (active_only = false, warehouse_kind = null) =>
      invoke<Warehouse[]>("list_warehouses", {
        activeOnly: active_only,
        warehouseKind: warehouse_kind ?? null,
      }),
    upsertWarehouse: (req) =>
      invoke<Warehouse>("upsert_warehouse", {
        req: { ...req, id: req.id ?? null, warehouse_kind: req.warehouse_kind ?? "mill" },
      }),
    getWarehouseStockSummary: (warehouse_id = null, warehouse_kind = null) =>
      invoke<WarehouseStockRow[]>("get_warehouse_stock_summary", {
        warehouseId: warehouse_id ?? null,
        warehouseKind: warehouse_kind ?? null,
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
    getPublicSyncStatus: () => invoke<SyncStatus>("get_public_sync_status"),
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

    // Custom Rice Milling (v2.1 Phase 4)
    searchCmCustomers: (q = "", limit = 20) =>
      invoke<CmCustomer[]>("search_cm_customers", { q, limit }),
    createCmOrder: (req: CreateCmOrderRequest) =>
      invoke<CmOrder>("create_cm_order", { req }),
    listCmOrders: (filter?: ListCmOrdersFilter) =>
      invoke<CmOrder[]>("list_cm_orders", { filter: filter ?? {} }),
    getCmOrder: (order_id: number) =>
      invoke<CmOrder>("get_cm_order", { orderId: order_id }),
    getCmOrderByQr: (code: string) =>
      invoke<CmOrder>("get_cm_order_by_qr", { code }),
    listCmRuns: (status = null, limit = 50, offset = 0) =>
      invoke<CmRun[]>("list_cm_runs", { status: status ?? null, limit, offset }),
    createCmRun: (remarks = "") =>
      invoke<CmRun>("create_cm_run", { req: { remarks } }),
    getCmRun: (run_id: number) =>
      invoke<CmRun>("get_cm_run", { runId: run_id }),
    scanCmBag: (run_id: number, code: string) =>
      invoke<ScanCmBagResponse>("scan_cm_bag", { runId: run_id, code }),
    completeCmRunOrder: (
      run_id: number,
      order_id: number,
      milled_rice_kg: number,
      milled_rice_bags = null
    ) =>
      invoke<CmOrder>("complete_cm_run_order", {
        runId: run_id,
        orderId: order_id,
        milledRiceKg: milled_rice_kg,
        milledRiceBags: milled_rice_bags ?? null,
      }),
    closeCmRun: (run_id: number, req: CloseCmRunRequest) =>
      invoke<CmRun>("close_cm_run", { runId: run_id, req }),
    recordCmPickup: (order_id: number, req: RecordCmPickupRequest) =>
      invoke<CmOrder>("record_cm_pickup", { orderId: order_id, req }),
    voidCmOrder: (order_id: number, reason: string) =>
      invoke<CmOrder>("void_cm_order", { orderId: order_id, reason }),
    voidCmRun: (run_id: number, reason: string) =>
      invoke<CmRun>("void_cm_run", { runId: run_id, reason }),
    getCmReports: (date_from = null, date_to = null) =>
      invoke<CmReportSummary>("get_cm_reports", {
        dateFrom: date_from ?? null,
        dateTo: date_to ?? null,
      }),
    getPublicCmStatus: async (public_token: string): Promise<PublicCmStatus> => {
      const [order, branding] = await Promise.all([
        invoke<CmOrder>("get_cm_order_by_qr", { code: public_token }),
        invoke<PublicBranding>("get_public_branding"),
      ]);
      return {
        mill_name: branding.mill_name,
        order_no: order.order_no,
        queue_code: order.queue_code,
        customer_name: order.customer_name,
        customer_phone_masked: maskPhonePdpa(order.customer_phone),
        rice_variety: order.rice_variety,
        paddy_bags: order.paddy_bags,
        paddy_weight_kg: order.paddy_weight_kg,
        status: order.status,
        milled_rice_kg: order.milled_rice_kg,
        milled_rice_bags: order.milled_rice_bags,
        picked_up_kg: order.picked_up_kg,
        remaining_pickup_kg: order.remaining_pickup_kg,
        fee_mode: order.fee_mode,
        service_fee: order.service_fee,
        payment_status: order.payment_status,
        created_at: order.created_at,
        updated_at: order.updated_at,
      };
    },
  };
}
