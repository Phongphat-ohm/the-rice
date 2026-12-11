import { invoke } from "@tauri-apps/api/core";
import type {
  AppSettings,
  AuditLogEntry,
  BackupFileInfo,
  Company,
  CreateRoleRequest,
  CreateUserRequest,
  DashboardSummary,
  EditMillingBatchRequest,
  ErrorLogEntry,
  MillingBatch,
  PermissionDef,
  Product,
  PublicBranding,
  ReportSummary,
  RoleInfo,
  SessionUser,
  SetupStatus,
  StartMillingBatchRequest,
  StockMovement,
  UpdateRoleRequest,
  UpdateUserRequest,
  UserInfo,
  Warehouse,
  WarehouseStockRow,
  WeighTicket,
  CompleteMillingBatchRequest,
} from "../types/models";

export const api = {
  getSetupStatus: () => invoke<SetupStatus>("get_setup_status"),
  completeInitialSetup: (req: {
    mill_name: string;
    mill_address: string;
    mill_phone: string;
    mill_tax_id: string;
    admin_username: string;
    admin_full_name: string;
    admin_password: string;
    buy_prefix: string;
    sell_prefix: string;
    rounding_mode: string;
    default_paper_size: string;
    queue_slip_width: string;
    warehouse_code: string;
    warehouse_name: string;
    warehouse_location: string;
    warehouse_capacity_tons: number;
    include_starter_products: boolean;
  }) => invoke<SessionUser>("complete_initial_setup", { req }),

  login: (username: string, password: string) =>
    invoke<SessionUser>("login", { req: { username, password } }),
  logout: () => invoke<void>("logout"),
  getCurrentUser: () => invoke<SessionUser | null>("get_current_user"),
  changePassword: (current_password: string, new_password: string) =>
    invoke<SessionUser>("change_password", {
      req: { current_password, new_password },
    }),
  listUsers: () => invoke<UserInfo[]>("list_users"),
  createUser: (req: CreateUserRequest) =>
    invoke<UserInfo>("create_user", {
      req: { ...req, overrides: req.overrides ?? [] },
    }),
  updateUser: (req: UpdateUserRequest) =>
    invoke<UserInfo>("update_user", { req }),
  updateUserStatus: (user_id: number, is_active: boolean) =>
    invoke<void>("update_user_status", { userId: user_id, isActive: is_active }),
  resetUserPassword: (user_id: number, new_password: string) =>
    invoke<void>("reset_user_password", {
      userId: user_id,
      newPassword: new_password,
    }),

  listPermissions: () => invoke<PermissionDef[]>("list_permissions"),
  listRoles: () => invoke<RoleInfo[]>("list_roles"),
  createRole: (req: CreateRoleRequest) => invoke<RoleInfo>("create_role", { req }),
  updateRole: (req: UpdateRoleRequest) => invoke<RoleInfo>("update_role", { req }),
  deleteRole: (role_id: number) => invoke<void>("delete_role", { roleId: role_id }),

  listCompanies: (active_only = false) =>
    invoke<Company[]>("list_companies", { activeOnly: active_only }),
  upsertCompany: (req: Omit<Company, "id" | "created_at"> & { id?: number | null }) =>
    invoke<Company>("upsert_company", { req: { ...req, id: req.id ?? null } }),
  listProducts: (active_only = false) =>
    invoke<Product[]>("list_products", { activeOnly: active_only }),
  upsertProduct: (
    req: Omit<Product, "id" | "created_at" | "default_warehouse_name"> & { id?: number | null }
  ) => invoke<Product>("upsert_product", { req: { ...req, id: req.id ?? null } }),

  listWarehouses: (active_only = false) =>
    invoke<Warehouse[]>("list_warehouses", { activeOnly: active_only }),
  upsertWarehouse: (req: Omit<Warehouse, "id" | "created_at"> & { id?: number | null }) =>
    invoke<Warehouse>("upsert_warehouse", { req: { ...req, id: req.id ?? null } }),
  getWarehouseStockSummary: (warehouse_id?: number | null) =>
    invoke<WarehouseStockRow[]>("get_warehouse_stock_summary", {
      warehouseId: warehouse_id ?? null,
    }),
  listStockMovements: (warehouse_id?: number | null, limit = 300) =>
    invoke<StockMovement[]>("list_stock_movements", {
      warehouseId: warehouse_id ?? null,
      limit,
    }),
  adjustStock: (req: {
    warehouse_id: number;
    product_id: number | null;
    product_name: string;
    product_category: string;
    quantity_kg: number;
    note: string;
  }) => invoke<void>("adjust_stock", { req }),
  transferStock: (req: {
    from_warehouse_id: number;
    to_warehouse_id: number;
    product_id: number | null;
    product_name: string;
    product_category: string;
    quantity_kg: number;
    note: string;
  }) => invoke<void>("transfer_stock", { req }),

  startMillingBatch: (req: StartMillingBatchRequest) =>
    invoke<MillingBatch>("start_milling_batch", { req }),
  completeMillingBatch: (req: CompleteMillingBatchRequest) =>
    invoke<MillingBatch>("complete_milling_batch", { req }),
  editMillingBatch: (req: EditMillingBatchRequest) =>
    invoke<MillingBatch>("edit_milling_batch", { req }),
  listMillingBatches: (filter?: {
    status?: string | null;
    date_from?: string | null;
    date_to?: string | null;
    search?: string | null;
    limit?: number | null;
  }) =>
    invoke<MillingBatch[]>("list_milling_batches", {
      filter: filter ?? {},
    }),
  getMillingBatch: (batch_id: number) =>
    invoke<MillingBatch>("get_milling_batch", { batchId: batch_id }),
  voidMillingBatch: (batch_id: number, reason: string) =>
    invoke<MillingBatch>("void_milling_batch", { batchId: batch_id, reason }),

  savePendingTicket: (req: {
    transaction_type: string;
    license_plate: string;
    company_id: number | null;
    company_name: string;
    product_id: number | null;
    product_name: string;
    product_category: string;
    warehouse_id: number | null;
    warehouse_name: string;
    time_in?: string | null;
    weight_in: number;
    unit_price: number;
    price_unit: string;
    weight_deduct_value: number;
    weight_deduct_mode: string;
    money_deduct_value: number;
    money_deduct_mode: string;
    remarks: string;
  }) => invoke<WeighTicket>("save_pending_ticket", { req }),

  completeTicket: (req: {
    ticket_id?: number | null;
    transaction_type: string;
    license_plate: string;
    company_id: number | null;
    company_name: string;
    product_id: number | null;
    product_name: string;
    product_category: string;
    warehouse_id: number | null;
    warehouse_name: string;
    time_in?: string | null;
    time_out?: string | null;
    weight_in: number;
    weight_out: number;
    weight_deduct_value: number;
    weight_deduct_mode: string;
    unit_price: number;
    price_unit: string;
    money_deduct_value: number;
    money_deduct_mode: string;
    remarks: string;
  }) => invoke<WeighTicket>("complete_ticket", { req }),

  listPendingTickets: (transaction_type?: string | null) =>
    invoke<WeighTicket[]>("list_pending_tickets", {
      transactionType: transaction_type ?? null,
    }),
  listTickets: (filter: {
    date_from?: string | null;
    date_to?: string | null;
    transaction_type?: string | null;
    status?: string | null;
    search?: string | null;
    limit?: number | null;
    offset?: number | null;
  }) => invoke<WeighTicket[]>("list_tickets", { filter }),
  getTicket: (ticket_id: number) =>
    invoke<WeighTicket>("get_ticket", { ticketId: ticket_id }),
  findPendingByCode: (code: string, transaction_type?: string | null) =>
    invoke<WeighTicket>("find_pending_by_code", {
      code,
      transactionType: transaction_type ?? null,
    }),
  findCompletedByCode: (code: string) =>
    invoke<WeighTicket>("find_completed_by_code", { code }),
  markTicketPaid: (req: {
    ticket_id: number;
    payment_method: "cash" | "transfer" | "cheque";
    payment_reference: string;
  }) => invoke<WeighTicket>("mark_ticket_paid", { req }),
  voidTicket: (ticket_id: number, reason: string, confirm_paid_void = false) =>
    invoke<WeighTicket>("void_ticket", {
      ticketId: ticket_id,
      reason,
      confirmPaidVoid: confirm_paid_void,
    }),

  getDashboardSummary: () => invoke<DashboardSummary>("get_dashboard_summary"),
  getReportSummary: (filter: {
    date_from: string;
    date_to: string;
    transaction_type?: string | null;
  }) => invoke<ReportSummary>("get_report_summary", { filter }),

  getPublicBranding: () => invoke<PublicBranding>("get_public_branding"),
  getSettings: () => invoke<AppSettings>("get_settings"),
  updateSettings: (req: Omit<AppSettings, "data_dir" | "backups_dir">) =>
    invoke<AppSettings>("update_settings", { req }),
  listAuditLogs: (limit = 200) =>
    invoke<AuditLogEntry[]>("list_audit_logs", { limit }),
  listErrorLogs: (limit = 200) =>
    invoke<ErrorLogEntry[]>("list_error_logs", { limit }),
  createBackup: () => invoke<BackupFileInfo>("create_backup"),
  listBackups: () => invoke<BackupFileInfo[]>("list_backups"),
  restoreBackup: (backup_path: string) =>
    invoke<string>("restore_backup", { backupPath: backup_path }),
  saveExportFile: (filename: string, bytes: number[]) =>
    invoke<string>("save_export_file", { filename, bytes }),
  openFileInOs: (path: string) => invoke<void>("open_file_in_os", { path }),
  resetSystem: (mode: "transactions_only" | "factory_reset", admin_password: string) =>
    invoke<string>("reset_system", { mode, adminPassword: admin_password }),
};
