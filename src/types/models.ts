export type UserRole = "admin" | "operator";
export type OverrideEffect = "grant" | "deny";
export type TransactionType = "buy" | "sell";
export type TicketStatus = "pending_out" | "completed" | "voided";
export type WeightDeductMode = "percent" | "kg";
export type PriceUnit = "kg" | "ton";
export type MoneyDeductMode = "flat" | "per_ton";
export type RoundingMode = "two_decimals" | "whole_baht";
export type PaperSize = "a5_landscape" | "a4_half_duplicate" | "a4_full";
export type QueueSlipWidth = "58mm" | "80mm";

export interface SetupStatus {
  is_initialized: boolean;
}

export interface OnlineInitialSetupRequest {
  server_url: string;
  station_code: string;
  device_name: string;
  username: string;
  password: string;
  mill_id?: string | null;
}

export interface OnlineInitialSetupResult {
  user: SessionUser;
  mill_name: string;
  station_code: string;
  pulled_events: number;
  sync_warning: string | null;
}

export interface PermissionDef {
  key: string;
  group: string;
  group_label: string;
  label: string;
  description: string;
  default_operator: boolean;
}

export interface UserPermissionOverride {
  permission_key: string;
  effect: OverrideEffect;
}

export interface RoleInfo {
  id: number;
  code: string;
  name: string;
  description: string;
  is_system: boolean;
  is_super_admin: boolean;
  user_count: number;
  permissions: string[];
  created_at: string;
  updated_at: string;
}

export interface CreateRoleRequest {
  code: string;
  name: string;
  description: string;
  permissions: string[];
}

export interface UpdateRoleRequest {
  id: number;
  name: string;
  description: string;
  permissions: string[];
}

export interface SessionUser {
  id: number;
  username: string;
  full_name: string;
  role: UserRole;
  role_id: number;
  role_code: string;
  role_name: string;
  is_super_admin: boolean;
  permissions: string[];
  must_change_password: boolean;
}

export interface UserInfo {
  id: number;
  username: string;
  full_name: string;
  role: UserRole;
  role_id: number;
  role_code: string;
  role_name: string;
  is_super_admin: boolean;
  is_active: boolean;
  must_change_password: boolean;
  overrides: UserPermissionOverride[];
  created_at: string;
}

export interface CreateUserRequest {
  username: string;
  password: string;
  full_name: string;
  role_id: number;
  overrides?: UserPermissionOverride[];
}

export interface UpdateUserRequest {
  id: number;
  full_name: string;
  role_id: number;
  is_active: boolean;
  overrides: UserPermissionOverride[];
}

export interface Company {
  id: number;
  code: string;
  name: string;
  phone: string;
  address: string;
  tax_id: string;
  company_type: "supplier" | "buyer" | "both";
  is_active: boolean;
  created_at: string;
}

export interface Product {
  id: number;
  code: string;
  name: string;
  category: "paddy" | "milled_rice" | "broken_rice" | "bran" | "husk" | "other";
  default_price: number;
  default_price_unit: PriceUnit;
  default_warehouse_id: number | null;
  default_warehouse_name: string;
  is_active: boolean;
  created_at: string;
}

export type WarehouseKind = "mill" | "custody";

export interface Warehouse {
  id: number;
  code: string;
  name: string;
  location: string;
  capacity_tons: number;
  warehouse_kind?: WarehouseKind;
  is_active: boolean;
  created_at: string;
}

export interface WarehouseStockRow {
  warehouse_id: number;
  warehouse_name: string;
  warehouse_kind?: WarehouseKind;
  product_id: number | null;
  product_name: string;
  product_category: string;
  total_kg: number;
  total_tons: number;
}

export interface StockMovement {
  id: number;
  warehouse_id: number;
  warehouse_name_snapshot: string;
  product_id: number | null;
  product_name_snapshot: string;
  product_category_snapshot: string;
  movement_type: "in" | "out" | "adjust" | "transfer_in" | "transfer_out" | "void_reversal";
  quantity_kg: number;
  reference_no: string;
  note: string;
  created_by: string;
  created_at: string;
}

export interface WeighTicket {
  id: number;
  ticket_no: string;
  queue_code: string;
  transaction_type: TransactionType;
  status: TicketStatus;
  license_plate: string;
  company_id: number | null;
  company_code: string;
  company_name_snapshot: string;
  product_id: number | null;
  product_code: string;
  product_name_snapshot: string;
  product_category_snapshot: string;
  warehouse_id: number | null;
  warehouse_name_snapshot: string;
  time_in: string;
  time_out: string | null;
  weight_deduct_value: number;
  weight_deduct_mode: WeightDeductMode;
  unit_price: number;
  price_unit: PriceUnit;
  money_deduct_value: number;
  money_deduct_mode: MoneyDeductMode;
  weight_in: number;
  weight_out: number;
  net_weight: number;
  weight_deduct_amount: number;
  remaining_weight: number;
  gross_amount: number;
  money_deduct_amount: number;
  net_amount: number;
  remarks: string;
  payment_status: "unpaid" | "paid" | "voided";
  payment_method: "" | "cash" | "transfer" | "cheque";
  payment_reference: string;
  paid_at: string | null;
  paid_by: string | null;
  void_reason: string | null;
  voided_by: string | null;
  voided_at: string | null;
  created_by: string;
  created_at: string;
  updated_at: string;
}

export interface DashboardSummary {
  today_date: string;
  today_buy_count: number;
  today_buy_weight: number;
  today_buy_amount: number;
  today_sell_count: number;
  today_sell_weight: number;
  today_sell_amount: number;
  pending_trucks_count: number;
}

export interface GroupSummaryRow {
  label: string;
  transaction_type: TransactionType;
  ticket_count: number;
  total_net_weight: number;
  total_remaining_weight: number;
  total_gross_amount: number;
  total_money_deduct: number;
  total_net_amount: number;
}

export interface ReportSummary {
  buy_count: number;
  buy_remaining_weight: number;
  buy_net_amount: number;
  sell_count: number;
  sell_remaining_weight: number;
  sell_net_amount: number;
  by_product: GroupSummaryRow[];
  by_company: GroupSummaryRow[];
  by_day: GroupSummaryRow[];
}

export interface PublicBranding {
  mill_name: string;
}

export interface AppSettings {
  mill_name: string;
  mill_address: string;
  mill_phone: string;
  mill_tax_id: string;
  buy_prefix: string;
  sell_prefix: string;
  rounding_mode: RoundingMode;
  default_paper_size: PaperSize;
  queue_slip_width: QueueSlipWidth;
  auto_open_queue_slip: boolean;
  sig_weigher_name: string;
  sig_payer_name: string;
  sig_receiver_name: string;
  allow_manual_signer_edit: boolean;
  data_dir: string;
  backups_dir: string;
}

export interface AuditLogEntry {
  id: number;
  user_id: number;
  username: string;
  action: string;
  entity_type: string;
  entity_id: string;
  before_json: string | null;
  after_json: string | null;
  created_at: string;
}

export interface ErrorLogEntry {
  id: number;
  operation: string;
  username: string;
  error_message: string;
  context: string;
  created_at: string;
}

export interface BackupFileInfo {
  filename: string;
  full_path: string;
  size_bytes: number;
  modified_at: string;
}

export type MillingStatus = "in_progress" | "completed" | "voided";

export interface MillingInputItem {
  id: number;
  batch_id: number;
  warehouse_id: number;
  warehouse_name_snapshot: string;
  product_id: number | null;
  product_name_snapshot: string;
  product_category_snapshot: string;
  quantity_kg: number;
}

export interface MillingOutputItem {
  id: number;
  batch_id: number;
  warehouse_id: number;
  warehouse_name_snapshot: string;
  product_id: number | null;
  product_name_snapshot: string;
  product_category_snapshot: string;
  quantity_kg: number;
  yield_percent: number;
}

export interface MillingRevision {
  id: number;
  batch_id: number;
  revision_no: number;
  reason: string;
  summary_note: string;
  edited_by: string;
  edited_at: string;
}

export interface MillingBatch {
  id: number;
  run_id?: number | null;
  batch_no: string;
  status: MillingStatus;
  started_at: string;
  completed_at: string | null;
  total_input_kg: number;
  total_output_kg: number;
  milled_rice_kg: number;
  loss_kg: number;
  loss_percent: number;
  yield_percent: number;
  milled_rice_percent: number;
  remarks: string;
  void_reason: string | null;
  voided_by: string | null;
  voided_at: string | null;
  created_by: string;
  created_at: string;
  updated_at: string;
  inputs: MillingInputItem[];
  outputs: MillingOutputItem[];
  revisions: MillingRevision[];
}

export interface MillingLinePayload {
  warehouse_id: number;
  product_id: number | null;
  product_name: string;
  product_category: string;
  quantity_kg: number;
}

export interface StartMillingBatchRequest {
  run_id?: number | null;
  inputs: MillingLinePayload[];
  outputs?: MillingLinePayload[] | null;
  remarks: string;
}

export interface CompleteMillingBatchRequest {
  batch_id: number;
  outputs: MillingLinePayload[];
  remarks?: string | null;
}

export interface EditMillingBatchRequest {
  batch_id: number;
  inputs: MillingLinePayload[];
  outputs?: MillingLinePayload[] | null;
  remarks: string;
  reason: string;
}

// ---------------------------------------------------------------------------
// Phase 4: Hybrid Cloud Sync Types
// ---------------------------------------------------------------------------

export interface DeviceConfig {
  mode: "offline" | "online";
  server_url: string;
  mill_id: string;
  station_code: string;
  device_id: string;
  last_pulled_cursor: number;
  has_tokens: boolean;
  updated_at: string;
}

export interface SyncStatus {
  mode: "offline" | "online";
  state: "offline" | "idle" | "syncing" | "error";
  station_code: string;
  server_url: string;
  pending_count: number;
  conflict_count: number;
  last_synced_at: string | null;
  last_error: string | null;
}

export interface SyncConflict {
  id: number;
  cloud_id: string | null;
  event_id: string;
  entity_table: string;
  entity_uuid: string;
  local_json: Record<string, unknown>;
  incoming_json: Record<string, unknown>;
  reason: string;
  status: "pending" | "resolved" | "dismissed";
  resolution: Record<string, unknown> | null;
  resolved_by: string | null;
  resolved_at: string | null;
  created_at: string;
}

export interface ConfigureOnlineSyncRequest {
  server_url: string;
  station_code: string;
  device_name: string;
  username: string;
  password: string;
  mill_id?: string | null;
}

export interface ResolveConflictRequest {
  conflict_id: number;
  action: "keep_server" | "apply_incoming" | "dismiss";
  note: string;
}

export interface ResyncResult {
  backup_filename: string;
  pulled_events: number;
  latest_seq: number;
}

// ---------------------------------------------------------------------------
// Phase 5: Legacy Offline-to-Online Migration Types
// ---------------------------------------------------------------------------

export interface MigrationTableCounts {
  warehouses: number;
  companies: number;
  products: number;
  weigh_tickets: number;
  stock_movements: number;
  milling_batches: number;
  milling_revisions: number;
  roles: number;
  users: number;
  audit_logs: number;
}

export interface WarehouseStockParity {
  warehouse_uuid: string;
  warehouse_code: string;
  warehouse_name: string;
  total_kg: number;
}

export interface MigrationParitySnapshot {
  counts: MigrationTableCounts;
  buy_count: number;
  buy_net_amount: number;
  sell_count: number;
  sell_net_amount: number;
  warehouses_stock: WarehouseStockParity[];
  latest_seq: number;
}

export interface PreflightReport {
  ready: boolean;
  errors: string[];
  warnings: string[];
  snapshot: MigrationParitySnapshot;
}

export interface MigrationUploadRequest {
  server_url: string;
  station_code: string;
  device_name: string;
  username: string;
  password: string;
  bootstrap_if_empty: boolean;
}

export interface MigrationProgressPayload {
  table: string;
  step_index: number;
  total_steps: number;
  uploaded_rows: number;
  total_rows: number;
  percent: number;
}

export interface MigrationUploadResult {
  backup_filename: string;
  mill_id: string;
  station_code: string;
  total_uploaded: number;
  total_skipped: number;
  latest_seq: number;
}

export interface ParityDiff {
  field: string;
  label: string;
  local_value: string;
  cloud_value: string;
}

export interface ParityComparisonResult {
  matched: boolean;
  local: MigrationParitySnapshot;
  cloud: MigrationParitySnapshot;
  diffs: ParityDiff[];
}

// ---------------------------------------------------------------------------
// v2.1: Custom Rice Milling (ระบบฝากสีข้าว) Types
// ---------------------------------------------------------------------------

export type CmOrderStatus =
  | "queued"
  | "milling"
  | "ready"
  | "partial_pickup"
  | "picked_up"
  | "voided";

export type CmBagStatus = "waiting" | "scanned" | "milled" | "voided";
export type CmRunStatus = "open" | "completed" | "voided";
export type CmFeeMode = "paid" | "byproduct_exchange";
export type CmFeeUnit = "per_kg" | "per_bag" | "flat";
export type CmByproductKind =
  | "fine_bran"
  | "coarse_bran"
  | "broken_rice"
  | "husk"
  | "other";

export interface CmCustomer {
  id: number;
  full_name: string;
  phone: string;
  address: string;
  note: string;
  is_active: boolean;
  created_at: string;
  updated_at: string;
}

export interface CmBag {
  id: number;
  order_id: number;
  bag_index: number;
  bag_total: number;
  bag_tag_code: string;
  status: CmBagStatus;
  run_id: number | null;
  scanned_at: string | null;
  scanned_by: string | null;
  milled_at: string | null;
}

export interface CmPickup {
  id: number;
  order_id: number;
  pickup_kg: number;
  pickup_bags: number;
  receiver_name: string;
  fee_paid: number;
  payment_method: string;
  payment_reference: string;
  note: string;
  created_by: string;
  created_at: string;
}

export interface CmOrder {
  id: number;
  order_no: string;
  queue_code: string;
  public_token: string;
  customer_id: number | null;
  customer_name: string;
  customer_phone: string;
  product_id: number | null;
  rice_variety: string;
  custody_warehouse_id: number | null;
  custody_warehouse_name: string;
  paddy_bags: number;
  paddy_weight_kg: number | null;
  milled_rice_kg: number;
  milled_rice_bags: number | null;
  yield_percent: number | null;
  picked_up_kg: number;
  picked_up_bags: number;
  remaining_pickup_kg: number;
  fee_mode: CmFeeMode;
  fee_unit: CmFeeUnit;
  fee_rate: number;
  service_fee: number;
  payment_status: "unpaid" | "paid" | "waived" | "voided";
  payment_method: string;
  payment_reference: string;
  paid_at: string | null;
  paid_by: string | null;
  status: CmOrderStatus;
  remarks: string;
  void_reason: string | null;
  voided_by: string | null;
  voided_at: string | null;
  created_by: string;
  created_at: string;
  updated_at: string;
  bags: CmBag[];
  pickups: CmPickup[];
}

export interface CreateCmOrderRequest {
  customer_id?: number | null;
  customer_name: string;
  customer_phone?: string;
  customer_address?: string;
  product_id?: number | null;
  rice_variety: string;
  custody_warehouse_id?: number | null;
  paddy_bags: number;
  paddy_weight_kg?: number | null;
  fee_mode: CmFeeMode;
  fee_unit?: CmFeeUnit;
  fee_rate?: number;
  remarks?: string;
}

export interface ListCmOrdersFilter {
  status?: string | null;
  date_from?: string | null;
  date_to?: string | null;
  q?: string | null;
  limit?: number | null;
  offset?: number | null;
}

export interface CmRunOrder {
  id: number;
  run_id: number;
  order_id: number;
  order_no: string;
  customer_name: string;
  rice_variety: string;
  paddy_bags: number;
  paddy_weight_kg: number | null;
  scanned_bags: number;
  milled_rice_kg: number;
  milled_rice_bags: number | null;
  order_status: CmOrderStatus;
  completed_at: string | null;
  completed_by: string | null;
}

export interface CmByproduct {
  id: number;
  run_id: number;
  kind: CmByproductKind;
  product_id: number | null;
  product_name: string;
  warehouse_id: number | null;
  warehouse_name: string;
  quantity_kg: number;
  belongs_to_mill: boolean;
  note: string;
  created_by: string;
  created_at: string;
}

export interface CmRun {
  id: number;
  run_no: string;
  status: CmRunStatus;
  started_at: string;
  completed_at: string | null;
  total_orders: number;
  total_paddy_bags: number;
  weighed_paddy_kg: number;
  total_milled_rice_kg: number;
  total_milled_rice_bags: number;
  total_byproducts_kg: number;
  milled_rice_yield_percent: number | null;
  remarks: string;
  void_reason: string | null;
  voided_by: string | null;
  voided_at: string | null;
  created_by: string;
  created_at: string;
  updated_at: string;
  orders: CmRunOrder[];
  byproducts: CmByproduct[];
}

export interface ScanCmBagResponse {
  bag: CmBag;
  order_id: number;
  order_no: string;
  order_status: CmOrderStatus;
  scanned_bags: number;
  total_bags: number;
}

export interface CloseCmRunByproductItem {
  kind: CmByproductKind;
  product_id?: number | null;
  product_name: string;
  warehouse_id?: number | null;
  quantity_kg: number;
  belongs_to_mill?: boolean;
  note?: string;
}

export interface CloseCmRunRequest {
  byproducts: CloseCmRunByproductItem[];
  remarks?: string | null;
}

export interface RecordCmPickupRequest {
  pickup_kg: number;
  pickup_bags?: number;
  receiver_name?: string;
  pay_fee?: boolean;
  payment_method?: string;
  payment_reference?: string;
  note?: string;
}

export interface PublicCmStatus {
  mill_name: string;
  order_no: string;
  queue_code: string;
  customer_name: string;
  customer_phone_masked: string;
  rice_variety: string;
  paddy_bags: number;
  paddy_weight_kg: number | null;
  status: CmOrderStatus;
  milled_rice_kg: number;
  milled_rice_bags: number | null;
  picked_up_kg: number;
  remaining_pickup_kg: number;
  fee_mode: CmFeeMode;
  service_fee: number;
  payment_status: "unpaid" | "paid" | "waived" | "voided";
  created_at: string;
  updated_at: string;
}

export interface CmReportDailyRow {
  date: string;
  order_count: number;
  total_paddy_bags: number;
  total_milled_rice_kg: number;
  total_service_fee: number;
}

export interface CmReportByproductRow {
  kind: CmByproductKind;
  total_kg: number;
  mill_kg: number;
}

export interface CmReportSummary {
  total_orders: number;
  completed_orders: number;
  voided_orders: number;
  total_paddy_bags: number;
  weighed_paddy_kg: number;
  total_milled_rice_kg: number;
  avg_yield_percent: number | null;
  total_byproducts_kg: number;
  mill_byproducts_kg: number;
  total_service_fee: number;
  paid_service_fee: number;
  unpaid_service_fee: number;
  queued_count: number;
  milling_count: number;
  ready_for_pickup_count: number;
  partial_pickup_count: number;
  pending_pickup_rice_kg: number;
  by_day: CmReportDailyRow[];
  by_byproduct_kind: CmReportByproductRow[];
}
