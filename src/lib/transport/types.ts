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

export interface RuntimeCapabilities {
  isDesktop: boolean;
  isWeb: boolean;
  readOnlyMode: boolean;
  canWeigh: boolean;
  canWritePayments: boolean;
  canWriteMaster: boolean;
  canWriteWarehouses: boolean;
  canWriteStock: boolean;
  canWriteMilling: boolean;
  canWriteCustomMilling: boolean;
  canWriteSettings: boolean;
  canManageUsers: boolean;
  canExportFiles: boolean;
  supportedTabs: readonly string[];
}

export interface WebConfigPayload {
  is_initialized: boolean;
  mill_name: string;
  read_only_mode: boolean;
  version: string;
  capabilities: {
    weigh: boolean;
    payments: boolean;
    master: boolean;
    warehouses: boolean;
    stock_adjust: boolean;
    milling: boolean;
    custom_milling?: boolean;
    settings: boolean;
    users: boolean;
    exports: boolean;
  };
}

export interface ApiTransport {
  getSetupStatus(): Promise<SetupStatus>;
  completeInitialSetup(req: {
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
  }): Promise<SessionUser>;
  completeOnlineInitialSetup(req: OnlineInitialSetupRequest): Promise<OnlineInitialSetupResult>;

  login(username: string, password: string): Promise<SessionUser>;
  logout(): Promise<void>;
  getCurrentUser(): Promise<SessionUser | null>;
  changePassword(current_password: string, new_password: string): Promise<SessionUser>;
  listUsers(): Promise<UserInfo[]>;
  createUser(req: CreateUserRequest): Promise<UserInfo>;
  updateUser(req: UpdateUserRequest): Promise<UserInfo>;
  updateUserStatus(user_id: number, is_active: boolean): Promise<void>;
  resetUserPassword(user_id: number, new_password: string): Promise<void>;

  listPermissions(): Promise<PermissionDef[]>;
  listRoles(): Promise<RoleInfo[]>;
  createRole(req: CreateRoleRequest): Promise<RoleInfo>;
  updateRole(req: UpdateRoleRequest): Promise<RoleInfo>;
  deleteRole(role_id: number): Promise<void>;

  listCompanies(active_only?: boolean): Promise<Company[]>;
  upsertCompany(
    req: Omit<Company, "id" | "created_at"> & { id?: number | null }
  ): Promise<Company>;
  listProducts(active_only?: boolean): Promise<Product[]>;
  upsertProduct(
    req: Omit<Product, "id" | "created_at" | "default_warehouse_name"> & { id?: number | null }
  ): Promise<Product>;

  listWarehouses(active_only?: boolean, warehouse_kind?: string | null): Promise<Warehouse[]>;
  upsertWarehouse(
    req: Omit<Warehouse, "id" | "created_at"> & { id?: number | null }
  ): Promise<Warehouse>;
  getWarehouseStockSummary(
    warehouse_id?: number | null,
    warehouse_kind?: string | null
  ): Promise<WarehouseStockRow[]>;
  listStockMovements(warehouse_id?: number | null, limit?: number): Promise<StockMovement[]>;
  adjustStock(req: {
    warehouse_id: number;
    product_id: number | null;
    product_name: string;
    product_category: string;
    quantity_kg: number;
    note: string;
  }): Promise<void>;
  transferStock(req: {
    from_warehouse_id: number;
    to_warehouse_id: number;
    product_id: number | null;
    product_name: string;
    product_category: string;
    quantity_kg: number;
    note: string;
  }): Promise<void>;

  startMillingBatch(req: StartMillingBatchRequest): Promise<MillingBatch>;
  completeMillingBatch(req: CompleteMillingBatchRequest): Promise<MillingBatch>;
  editMillingBatch(req: EditMillingBatchRequest): Promise<MillingBatch>;
  listMillingBatches(filter?: {
    status?: string | null;
    date_from?: string | null;
    date_to?: string | null;
    search?: string | null;
    limit?: number | null;
  }): Promise<MillingBatch[]>;
  getMillingBatch(batch_id: number): Promise<MillingBatch>;
  voidMillingBatch(batch_id: number, reason: string): Promise<MillingBatch>;

  savePendingTicket(req: {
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
  }): Promise<WeighTicket>;

  completeTicket(req: {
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
  }): Promise<WeighTicket>;

  listPendingTickets(transaction_type?: string | null): Promise<WeighTicket[]>;
  listTickets(filter: {
    date_from?: string | null;
    date_to?: string | null;
    transaction_type?: string | null;
    status?: string | null;
    search?: string | null;
    limit?: number | null;
    offset?: number | null;
  }): Promise<WeighTicket[]>;
  getTicket(ticket_id: number): Promise<WeighTicket>;
  findPendingByCode(code: string, transaction_type?: string | null): Promise<WeighTicket>;
  findCompletedByCode(code: string): Promise<WeighTicket>;
  markTicketPaid(req: {
    ticket_id: number;
    payment_method: "cash" | "transfer" | "cheque";
    payment_reference: string;
  }): Promise<WeighTicket>;
  voidTicket(
    ticket_id: number,
    reason: string,
    confirm_paid_void?: boolean
  ): Promise<WeighTicket>;

  getDashboardSummary(): Promise<DashboardSummary>;
  getReportSummary(filter: {
    date_from: string;
    date_to: string;
    transaction_type?: string | null;
  }): Promise<ReportSummary>;

  getPublicBranding(): Promise<PublicBranding>;
  getSettings(): Promise<AppSettings>;
  updateSettings(req: Omit<AppSettings, "data_dir" | "backups_dir">): Promise<AppSettings>;
  listAuditLogs(limit?: number): Promise<AuditLogEntry[]>;
  listErrorLogs(limit?: number): Promise<ErrorLogEntry[]>;
  createBackup(): Promise<BackupFileInfo>;
  listBackups(): Promise<BackupFileInfo[]>;
  restoreBackup(backup_path: string): Promise<string>;
  saveExportFile(filename: string, bytes: number[]): Promise<string>;
  openFileInOs(path: string): Promise<void>;
  resetSystem(mode: "transactions_only" | "factory_reset", admin_password: string): Promise<string>;

  getSyncConfig(): Promise<DeviceConfig>;
  getSyncStatus(): Promise<SyncStatus>;
  getPublicSyncStatus(): Promise<SyncStatus>;
  configureOnlineSync(req: ConfigureOnlineSyncRequest): Promise<DeviceConfig>;
  switchToOfflineMode(): Promise<DeviceConfig>;
  triggerSyncNow(): Promise<SyncStatus>;
  listSyncConflicts(status?: string): Promise<SyncConflict[]>;
  resolveSyncConflict(req: ResolveConflictRequest): Promise<void>;
  resyncFromCloud(): Promise<ResyncResult>;

  migrationPreflight(): Promise<PreflightReport>;
  migrationUpload(req: MigrationUploadRequest): Promise<MigrationUploadResult>;
  migrationVerifyParity(): Promise<ParityComparisonResult>;
  migrationFinalizeOnline(latest_seq: number): Promise<DeviceConfig>;

  // Custom Rice Milling (v2.1 Phase 4)
  searchCmCustomers(q?: string, limit?: number): Promise<CmCustomer[]>;
  createCmOrder(req: CreateCmOrderRequest): Promise<CmOrder>;
  listCmOrders(filter?: ListCmOrdersFilter): Promise<CmOrder[]>;
  getCmOrder(order_id: number): Promise<CmOrder>;
  getCmOrderByQr(code: string): Promise<CmOrder>;
  listCmRuns(status?: string | null, limit?: number, offset?: number): Promise<CmRun[]>;
  createCmRun(remarks?: string): Promise<CmRun>;
  getCmRun(run_id: number): Promise<CmRun>;
  scanCmBag(run_id: number, code: string): Promise<ScanCmBagResponse>;
  completeCmRunOrder(
    run_id: number,
    order_id: number,
    milled_rice_kg: number,
    milled_rice_bags?: number | null
  ): Promise<CmOrder>;
  closeCmRun(run_id: number, req: CloseCmRunRequest): Promise<CmRun>;
  recordCmPickup(order_id: number, req: RecordCmPickupRequest): Promise<CmOrder>;
  voidCmOrder(order_id: number, reason: string): Promise<CmOrder>;
  voidCmRun(run_id: number, reason: string): Promise<CmRun>;
  getCmReports(date_from?: string | null, date_to?: string | null): Promise<CmReportSummary>;
  getPublicCmStatus(public_token: string): Promise<PublicCmStatus>;
}
