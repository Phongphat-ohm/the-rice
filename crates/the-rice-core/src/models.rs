use serde::{Deserialize, Serialize};

use crate::auth::UserPermissionOverride;

// ---------------------------------------------------------------------------
// Setup & System DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetupStatus {
    pub is_initialized: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InitialSetupRequest {
    pub mill_name: String,
    pub mill_address: String,
    pub mill_phone: String,
    pub mill_tax_id: String,
    pub admin_username: String,
    pub admin_full_name: String,
    pub admin_password: String,
    pub buy_prefix: String,
    pub sell_prefix: String,
    pub rounding_mode: String,
    pub default_paper_size: String,
    pub queue_slip_width: String,
    pub warehouse_code: String,
    pub warehouse_name: String,
    pub warehouse_location: String,
    pub warehouse_capacity_tons: f64,
    pub include_starter_products: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PublicBranding {
    pub mill_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub mill_name: String,
    pub mill_address: String,
    pub mill_phone: String,
    pub mill_tax_id: String,
    pub buy_prefix: String,
    pub sell_prefix: String,
    pub rounding_mode: String,
    pub default_paper_size: String,
    pub queue_slip_width: String,
    pub auto_open_queue_slip: bool,
    pub sig_weigher_name: String,
    pub sig_payer_name: String,
    pub sig_receiver_name: String,
    pub allow_manual_signer_edit: bool,
    pub data_dir: String,
    pub backups_dir: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateSettingsRequest {
    pub mill_name: String,
    pub mill_address: String,
    pub mill_phone: String,
    pub mill_tax_id: String,
    pub buy_prefix: String,
    pub sell_prefix: String,
    pub rounding_mode: String,
    pub default_paper_size: String,
    pub queue_slip_width: String,
    pub auto_open_queue_slip: bool,
    pub sig_weigher_name: String,
    pub sig_payer_name: String,
    pub sig_receiver_name: String,
    pub allow_manual_signer_edit: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditLogEntry {
    pub id: i64,
    pub user_id: i64,
    pub username: String,
    pub action: String,
    pub entity_type: String,
    pub entity_id: String,
    pub before_json: Option<String>,
    pub after_json: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErrorLogEntry {
    pub id: i64,
    pub operation: String,
    pub username: String,
    pub error_message: String,
    pub context: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupFileInfo {
    pub filename: String,
    pub full_path: String,
    pub size_bytes: u64,
    pub modified_at: String,
}

// ---------------------------------------------------------------------------
// Auth & Role DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserInfo {
    pub id: i64,
    pub username: String,
    pub full_name: String,
    pub role: String,
    pub role_id: i64,
    pub role_code: String,
    pub role_name: String,
    pub is_super_admin: bool,
    pub is_active: bool,
    pub must_change_password: bool,
    pub overrides: Vec<UserPermissionOverride>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateUserRequest {
    pub username: String,
    pub password: String,
    pub full_name: String,
    pub role_id: i64,
    #[serde(default)]
    pub overrides: Vec<UserPermissionOverride>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateUserRequest {
    pub id: i64,
    pub full_name: String,
    pub role_id: i64,
    pub is_active: bool,
    #[serde(default)]
    pub overrides: Vec<UserPermissionOverride>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChangePasswordRequest {
    pub current_password: String,
    pub new_password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoleInfo {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub description: String,
    pub is_system: bool,
    pub is_super_admin: bool,
    pub user_count: i64,
    pub permissions: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateRoleRequest {
    pub code: String,
    pub name: String,
    pub description: String,
    pub permissions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateRoleRequest {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub permissions: Vec<String>,
}

// ---------------------------------------------------------------------------
// Master Data DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Company {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub phone: String,
    pub address: String,
    pub tax_id: String,
    pub company_type: String,
    pub is_active: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpsertCompanyRequest {
    pub id: Option<i64>,
    pub code: String,
    pub name: String,
    pub phone: String,
    pub address: String,
    pub tax_id: String,
    pub company_type: String,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Product {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub category: String,
    pub default_price: f64,
    pub default_price_unit: String,
    pub default_warehouse_id: Option<i64>,
    pub default_warehouse_name: String,
    pub is_active: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpsertProductRequest {
    pub id: Option<i64>,
    pub code: String,
    pub name: String,
    pub category: String,
    pub default_price: f64,
    pub default_price_unit: String,
    pub default_warehouse_id: Option<i64>,
    pub is_active: bool,
}

// ---------------------------------------------------------------------------
// Warehouse & Stock DTOs
// ---------------------------------------------------------------------------

fn default_warehouse_kind() -> String {
    "mill".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Warehouse {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub location: String,
    pub capacity_tons: f64,
    #[serde(default = "default_warehouse_kind")]
    pub warehouse_kind: String,
    pub is_active: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpsertWarehouseRequest {
    pub id: Option<i64>,
    pub code: String,
    pub name: String,
    pub location: String,
    pub capacity_tons: f64,
    #[serde(default = "default_warehouse_kind")]
    pub warehouse_kind: String,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WarehouseStockRow {
    pub warehouse_id: i64,
    pub warehouse_name: String,
    #[serde(default = "default_warehouse_kind")]
    pub warehouse_kind: String,
    pub product_id: Option<i64>,
    pub product_name: String,
    pub product_category: String,
    pub total_kg: f64,
    pub total_tons: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockMovement {
    pub id: i64,
    pub warehouse_id: i64,
    pub warehouse_name_snapshot: String,
    pub product_id: Option<i64>,
    pub product_name_snapshot: String,
    pub product_category_snapshot: String,
    pub movement_type: String,
    pub quantity_kg: f64,
    pub reference_no: String,
    pub note: String,
    pub created_by: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdjustStockRequest {
    pub warehouse_id: i64,
    pub product_id: Option<i64>,
    pub product_name: String,
    pub product_category: String,
    pub quantity_kg: f64, // positive = add, negative = subtract
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransferStockRequest {
    pub from_warehouse_id: i64,
    pub to_warehouse_id: i64,
    pub product_id: Option<i64>,
    pub product_name: String,
    pub product_category: String,
    pub quantity_kg: f64, // must be > 0
    pub note: String,
}

// ---------------------------------------------------------------------------
// Weigh Ticket DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeighTicket {
    pub id: i64,
    pub ticket_no: String,
    pub queue_code: String,
    pub transaction_type: String,
    pub status: String,
    pub license_plate: String,
    pub company_id: Option<i64>,
    pub company_code: String,
    pub company_name_snapshot: String,
    pub product_id: Option<i64>,
    pub product_code: String,
    pub product_name_snapshot: String,
    pub product_category_snapshot: String,
    pub warehouse_id: Option<i64>,
    pub warehouse_name_snapshot: String,
    pub time_in: String,
    pub time_out: Option<String>,
    pub weight_deduct_value: f64,
    pub weight_deduct_mode: String,
    pub unit_price: f64,
    pub price_unit: String,
    pub money_deduct_value: f64,
    pub money_deduct_mode: String,
    pub weight_in: f64,
    pub weight_out: f64,
    pub net_weight: f64,
    pub weight_deduct_amount: f64,
    pub remaining_weight: f64,
    pub gross_amount: f64,
    pub money_deduct_amount: f64,
    pub net_amount: f64,
    pub remarks: String,
    pub payment_status: String,
    pub payment_method: String,
    pub payment_reference: String,
    pub paid_at: Option<String>,
    pub paid_by: Option<String>,
    pub void_reason: Option<String>,
    pub voided_by: Option<String>,
    pub voided_at: Option<String>,
    pub created_by: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavePendingTicketRequest {
    pub transaction_type: String,
    pub license_plate: String,
    pub company_id: Option<i64>,
    pub company_name: String,
    pub product_id: Option<i64>,
    pub product_name: String,
    pub product_category: String,
    pub warehouse_id: Option<i64>,
    pub warehouse_name: String,
    pub time_in: Option<String>,
    pub weight_in: f64,
    pub unit_price: f64,
    pub price_unit: String,
    pub weight_deduct_value: f64,
    pub weight_deduct_mode: String,
    pub money_deduct_value: f64,
    pub money_deduct_mode: String,
    pub remarks: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompleteTicketRequest {
    pub ticket_id: Option<i64>,
    pub transaction_type: String,
    pub license_plate: String,
    pub company_id: Option<i64>,
    pub company_name: String,
    pub product_id: Option<i64>,
    pub product_name: String,
    pub product_category: String,
    pub warehouse_id: Option<i64>,
    pub warehouse_name: String,
    pub time_in: Option<String>,
    pub time_out: Option<String>,
    pub weight_in: f64,
    pub weight_out: f64,
    pub weight_deduct_value: f64,
    pub weight_deduct_mode: String,
    pub unit_price: f64,
    pub price_unit: String,
    pub money_deduct_value: f64,
    pub money_deduct_mode: String,
    pub remarks: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TicketFilter {
    pub date_from: Option<String>,
    pub date_to: Option<String>,
    pub transaction_type: Option<String>,
    pub status: Option<String>,
    pub search: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarkPaidRequest {
    pub ticket_id: i64,
    pub payment_method: String, // "cash" | "transfer" | "cheque"
    pub payment_reference: String,
}

// ---------------------------------------------------------------------------
// Milling DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MillingInputItem {
    pub id: i64,
    pub batch_id: i64,
    pub warehouse_id: i64,
    pub warehouse_name_snapshot: String,
    pub product_id: Option<i64>,
    pub product_name_snapshot: String,
    pub product_category_snapshot: String,
    pub quantity_kg: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MillingOutputItem {
    pub id: i64,
    pub batch_id: i64,
    pub warehouse_id: i64,
    pub warehouse_name_snapshot: String,
    pub product_id: Option<i64>,
    pub product_name_snapshot: String,
    pub product_category_snapshot: String,
    pub quantity_kg: f64,
    pub yield_percent: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MillingRevision {
    pub id: i64,
    pub batch_id: i64,
    pub revision_no: i64,
    pub reason: String,
    pub summary_note: String,
    pub edited_by: String,
    pub edited_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MillingBatch {
    pub id: i64,
    #[serde(default)]
    pub run_id: Option<i64>,
    pub batch_no: String,
    pub status: String,
    pub started_at: String,
    pub completed_at: Option<String>,
    pub total_input_kg: f64,
    pub total_output_kg: f64,
    pub milled_rice_kg: f64,
    pub loss_kg: f64,
    pub loss_percent: f64,
    pub yield_percent: f64,
    pub milled_rice_percent: f64,
    pub remarks: String,
    pub void_reason: Option<String>,
    pub voided_by: Option<String>,
    pub voided_at: Option<String>,
    pub created_by: String,
    pub created_at: String,
    pub updated_at: String,
    pub inputs: Vec<MillingInputItem>,
    pub outputs: Vec<MillingOutputItem>,
    pub revisions: Vec<MillingRevision>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MillingInputRowReq {
    pub warehouse_id: i64,
    pub product_id: Option<i64>,
    pub product_name: String,
    pub product_category: String,
    pub quantity_kg: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MillingOutputRowReq {
    pub warehouse_id: i64,
    pub product_id: Option<i64>,
    pub product_name: String,
    pub product_category: String,
    pub quantity_kg: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StartMillingBatchRequest {
    #[serde(default)]
    pub run_id: Option<i64>,
    pub inputs: Vec<MillingInputRowReq>,
    pub outputs: Option<Vec<MillingOutputRowReq>>,
    pub remarks: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompleteMillingBatchRequest {
    pub batch_id: i64,
    pub outputs: Vec<MillingOutputRowReq>,
    pub remarks: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditMillingBatchRequest {
    pub batch_id: i64,
    pub inputs: Vec<MillingInputRowReq>,
    pub outputs: Option<Vec<MillingOutputRowReq>>,
    pub remarks: String,
    pub reason: String,
}

// ---------------------------------------------------------------------------
// Dashboard & Report DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardSummary {
    pub today_date: String,
    pub today_buy_count: i64,
    pub today_buy_weight: f64,
    pub today_buy_amount: f64,
    pub today_sell_count: i64,
    pub today_sell_weight: f64,
    pub today_sell_amount: f64,
    pub pending_trucks_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportFilter {
    pub date_from: String,
    pub date_to: String,
    pub transaction_type: Option<String>, // None | "buy" | "sell"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupSummaryRow {
    pub label: String,
    pub transaction_type: String,
    pub ticket_count: i64,
    pub total_net_weight: f64,
    pub total_remaining_weight: f64,
    pub total_gross_amount: f64,
    pub total_money_deduct: f64,
    pub total_net_amount: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportSummary {
    pub buy_count: i64,
    pub buy_remaining_weight: f64,
    pub buy_net_amount: f64,
    pub sell_count: i64,
    pub sell_remaining_weight: f64,
    pub sell_net_amount: f64,
    pub by_product: Vec<GroupSummaryRow>,
    pub by_company: Vec<GroupSummaryRow>,
    pub by_day: Vec<GroupSummaryRow>,
}
