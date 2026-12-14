use serde::{Deserialize, Serialize};

use crate::calculator::{round2, RoundingMode};
use crate::error::{CoreError, CoreResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CustomMillingOrderStatus {
    Queued,
    Milling,
    Ready,
    PartialPickup,
    PickedUp,
    Voided,
}

impl CustomMillingOrderStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Milling => "milling",
            Self::Ready => "ready",
            Self::PartialPickup => "partial_pickup",
            Self::PickedUp => "picked_up",
            Self::Voided => "voided",
        }
    }

    pub fn from_str(s: &str) -> CoreResult<Self> {
        match s {
            "queued" => Ok(Self::Queued),
            "milling" => Ok(Self::Milling),
            "ready" => Ok(Self::Ready),
            "partial_pickup" => Ok(Self::PartialPickup),
            "picked_up" => Ok(Self::PickedUp),
            "voided" => Ok(Self::Voided),
            _ => Err(CoreError::Validation(format!(
                "สถานะใบฝากสีข้าวไม่ถูกต้อง: {s}"
            ))),
        }
    }

    pub fn rank(&self) -> u8 {
        match self {
            Self::Queued => 0,
            Self::Milling => 1,
            Self::Ready => 2,
            Self::PartialPickup => 3,
            Self::PickedUp => 4,
            Self::Voided => 5,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CustomMillingBagStatus {
    Waiting,
    Scanned,
    Milled,
    Voided,
}

impl CustomMillingBagStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Waiting => "waiting",
            Self::Scanned => "scanned",
            Self::Milled => "milled",
            Self::Voided => "voided",
        }
    }

    pub fn from_str(s: &str) -> CoreResult<Self> {
        match s {
            "waiting" => Ok(Self::Waiting),
            "scanned" => Ok(Self::Scanned),
            "milled" => Ok(Self::Milled),
            "voided" => Ok(Self::Voided),
            _ => Err(CoreError::Validation(format!(
                "สถานะถุงข้าวฝากสีไม่ถูกต้อง: {s}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CustomMillingRunStatus {
    Open,
    Completed,
    Voided,
}

impl CustomMillingRunStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Completed => "completed",
            Self::Voided => "voided",
        }
    }

    pub fn from_str(s: &str) -> CoreResult<Self> {
        match s {
            "open" => Ok(Self::Open),
            "completed" => Ok(Self::Completed),
            "voided" => Ok(Self::Voided),
            _ => Err(CoreError::Validation(format!(
                "สถานะรอบสีข้าวฝากสีไม่ถูกต้อง: {s}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeeMode {
    Paid,
    ByproductExchange,
}

impl FeeMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Paid => "paid",
            Self::ByproductExchange => "byproduct_exchange",
        }
    }

    pub fn from_str(s: &str) -> CoreResult<Self> {
        match s {
            "paid" => Ok(Self::Paid),
            "byproduct_exchange" => Ok(Self::ByproductExchange),
            _ => Err(CoreError::Validation(format!(
                "โหมดค่าบริการฝากสีไม่ถูกต้อง: {s}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeeUnit {
    PerKg,
    PerBag,
    Flat,
}

impl FeeUnit {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::PerKg => "per_kg",
            Self::PerBag => "per_bag",
            Self::Flat => "flat",
        }
    }

    pub fn from_str(s: &str) -> CoreResult<Self> {
        match s {
            "per_kg" => Ok(Self::PerKg),
            "per_bag" => Ok(Self::PerBag),
            "flat" => Ok(Self::Flat),
            _ => Err(CoreError::Validation(format!(
                "หน่วยคิดค่าบริการฝากสีไม่ถูกต้อง: {s}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ByproductKind {
    FineBran,
    CoarseBran,
    BrokenRice,
    Husk,
    Other,
}

impl ByproductKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::FineBran => "fine_bran",
            Self::CoarseBran => "coarse_bran",
            Self::BrokenRice => "broken_rice",
            Self::Husk => "husk",
            Self::Other => "other",
        }
    }

    pub fn from_str(s: &str) -> CoreResult<Self> {
        match s {
            "fine_bran" => Ok(Self::FineBran),
            "coarse_bran" => Ok(Self::CoarseBran),
            "broken_rice" => Ok(Self::BrokenRice),
            "husk" => Ok(Self::Husk),
            "other" => Ok(Self::Other),
            _ => Err(CoreError::Validation(format!(
                "ประเภทผลพลอยได้ไม่ถูกต้อง: {s}"
            ))),
        }
    }
}

/// Enforce the custom milling order lifecycle:
/// - `queued` -> `milling` | `voided`
/// - `milling` -> `ready` | `voided`
/// - `ready` -> `partial_pickup` | `picked_up` | `voided`
/// - `partial_pickup` -> `partial_pickup` | `picked_up` | `voided`
/// - `picked_up` -> `voided`
/// - `voided` -> terminal
pub fn validate_order_transition(
    current: CustomMillingOrderStatus,
    next: CustomMillingOrderStatus,
) -> CoreResult<()> {
    use CustomMillingOrderStatus::*;
    match (current, next) {
        (Queued, Milling)
        | (Queued, Voided)
        | (Milling, Ready)
        | (Milling, Voided)
        | (Ready, PartialPickup)
        | (Ready, PickedUp)
        | (Ready, Voided)
        | (PartialPickup, PartialPickup)
        | (PartialPickup, PickedUp)
        | (PartialPickup, Voided)
        | (PickedUp, Voided) => Ok(()),
        (Voided, _) => Err(CoreError::Validation(
            "ใบฝากสีนี้ถูกยกเลิกไปแล้ว ไม่สามารถเปลี่ยนสถานะได้".into(),
        )),
        (PickedUp, _) => Err(CoreError::Validation(
            "ใบฝากสีนี้รับข้าวครบแล้ว ไม่สามารถย้อนสถานะกลับได้".into(),
        )),
        _ => Err(CoreError::Validation(format!(
            "ไม่สามารถเปลี่ยนสถานะใบฝากสีจาก '{}' เป็น '{}' ได้",
            current.as_str(),
            next.as_str()
        ))),
    }
}

/// Enforce the per-bag lifecycle:
/// - `waiting` -> `scanned` | `voided`
/// - `scanned` -> `milled` | `voided` (duplicate `scanned -> scanned` rejected)
/// - `milled` -> `voided`
/// - `voided` -> terminal
pub fn validate_bag_transition(
    current: CustomMillingBagStatus,
    next: CustomMillingBagStatus,
) -> CoreResult<()> {
    use CustomMillingBagStatus::*;
    match (current, next) {
        (Waiting, Scanned) | (Waiting, Voided) | (Scanned, Milled) | (Scanned, Voided)
        | (Milled, Voided) => Ok(()),
        (Scanned, Scanned) => Err(CoreError::Validation(
            "ถุงข้าวนี้ถูกสแกนเข้าเครื่องสีไปแล้ว (สแกนซ้ำ)".into(),
        )),
        (Voided, _) => Err(CoreError::Validation(
            "ถุงข้าวนี้ถูกยกเลิกไปแล้ว ไม่สามารถเปลี่ยนสถานะได้".into(),
        )),
        _ => Err(CoreError::Validation(format!(
            "ไม่สามารถเปลี่ยนสถานะถุงข้าวจาก '{}' เป็น '{}' ได้",
            current.as_str(),
            next.as_str()
        ))),
    }
}

/// Enforce the milling run lifecycle:
/// - `open` -> `completed` | `voided`
/// - `completed` -> `voided`
/// - `voided` -> terminal
pub fn validate_run_transition(
    current: CustomMillingRunStatus,
    next: CustomMillingRunStatus,
) -> CoreResult<()> {
    use CustomMillingRunStatus::*;
    match (current, next) {
        (Open, Completed) | (Open, Voided) | (Completed, Voided) => Ok(()),
        (Voided, _) => Err(CoreError::Validation(
            "รอบสีข้าวนี้ถูกยกเลิกไปแล้ว ไม่สามารถเปลี่ยนสถานะได้".into(),
        )),
        (Completed, Open) => Err(CoreError::Validation(
            "ไม่สามารถเปิดรอบสีข้าวที่ปิดไปแล้วกลับมาเป็นกำลังเปิดได้".into(),
        )),
        (Completed, Completed) => Err(CoreError::Validation(
            "รอบสีข้าวนี้ปิดรอบไปแล้ว".into(),
        )),
        (Open, Open) => Err(CoreError::Validation(
            "รอบสีข้าวนี้อยู่ในสถานะกำลังเปิดอยู่แล้ว".into(),
        )),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomMillingFeeInput {
    pub fee_mode: FeeMode,
    pub fee_unit: FeeUnit,
    pub fee_rate: f64,
    pub basis_weight_kg: f64,
    pub bag_count: u32,
    pub rounding_mode: RoundingMode,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomMillingFeeOutput {
    pub raw_fee: f64,
    pub service_fee: f64,
    pub mill_retains_byproducts: bool,
}

pub fn calculate_custom_milling_fee(
    input: &CustomMillingFeeInput,
) -> CoreResult<CustomMillingFeeOutput> {
    if !input.fee_rate.is_finite() || input.fee_rate < 0.0 {
        return Err(CoreError::Validation(
            "อัตราค่าบริการฝากสีต้องเป็นตัวเลขที่ไม่ติดลบ".into(),
        ));
    }
    if !input.basis_weight_kg.is_finite() || input.basis_weight_kg < 0.0 {
        return Err(CoreError::Validation(
            "น้ำหนักสำหรับคิดค่าบริการต้องเป็นตัวเลขที่ไม่ติดลบ".into(),
        ));
    }

    if input.fee_mode == FeeMode::ByproductExchange {
        return Ok(CustomMillingFeeOutput {
            raw_fee: 0.0,
            service_fee: 0.0,
            mill_retains_byproducts: true,
        });
    }

    let raw_fee = match input.fee_unit {
        FeeUnit::PerKg => round2(input.basis_weight_kg * input.fee_rate),
        FeeUnit::PerBag => round2((input.bag_count as f64) * input.fee_rate),
        FeeUnit::Flat => round2(input.fee_rate),
    };

    let service_fee = match input.rounding_mode {
        RoundingMode::TwoDecimals => round2(raw_fee),
        RoundingMode::WholeBaht => raw_fee.round(),
    };

    Ok(CustomMillingFeeOutput {
        raw_fee,
        service_fee,
        mill_retains_byproducts: false,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomMillingOrderSummaryInput {
    pub paddy_weight_kg: Option<f64>,
    pub paddy_bags: u32,
    pub milled_rice_kg: f64,
    pub milled_rice_bags: Option<u32>,
    pub picked_up_kg: f64,
    pub picked_up_bags: u32,
    pub fee_input: CustomMillingFeeInput,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomMillingOrderSummaryOutput {
    pub paddy_weight_kg: Option<f64>,
    pub milled_rice_kg: f64,
    pub milled_rice_bags: Option<u32>,
    pub picked_up_kg: f64,
    pub picked_up_bags: u32,
    pub remaining_pickup_kg: f64,
    pub remaining_pickup_bags: Option<u32>,
    pub is_fully_picked_up: bool,
    pub yield_percent: Option<f64>,
    pub service_fee: f64,
    pub mill_retains_byproducts: bool,
}

pub fn calculate_custom_milling_order_summary(
    input: &CustomMillingOrderSummaryInput,
) -> CoreResult<CustomMillingOrderSummaryOutput> {
    if input.paddy_bags == 0 {
        return Err(CoreError::Validation(
            "จำนวนถุงข้าวเปลือกต้องมากกว่า 0 ถุง".into(),
        ));
    }
    if let Some(paddy_kg) = input.paddy_weight_kg {
        if !paddy_kg.is_finite() || paddy_kg < 0.0 {
            return Err(CoreError::Validation(
                "น้ำหนักข้าวเปลือกต้องเป็นตัวเลขที่ไม่ติดลบ".into(),
            ));
        }
    }
    if !input.milled_rice_kg.is_finite() || input.milled_rice_kg < 0.0 {
        return Err(CoreError::Validation(
            "น้ำหนักข้าวสารต้องเป็นตัวเลขที่ไม่ติดลบ".into(),
        ));
    }
    if !input.picked_up_kg.is_finite() || input.picked_up_kg < 0.0 {
        return Err(CoreError::Validation(
            "น้ำหนักข้าวสารที่รับคืนแล้วต้องเป็นตัวเลขที่ไม่ติดลบ".into(),
        ));
    }

    let milled_rice_kg = round2(input.milled_rice_kg);
    let picked_up_kg = round2(input.picked_up_kg);

    if picked_up_kg > milled_rice_kg + 1e-6 {
        return Err(CoreError::Validation(format!(
            "น้ำหนักที่รับคืน ({:.2} กก.) มากกว่าน้ำหนักข้าวสารที่ได้ ({:.2} กก.)",
            picked_up_kg, milled_rice_kg
        )));
    }
    if let Some(milled_bags) = input.milled_rice_bags {
        if input.picked_up_bags > milled_bags {
            return Err(CoreError::Validation(format!(
                "จำนวนถุงที่รับคืน ({}) มากกว่าจำนวนถุงข้าวสารที่ได้ ({})",
                input.picked_up_bags, milled_bags
            )));
        }
    }

    let normalized_paddy = input.paddy_weight_kg.filter(|w| *w > 0.0).map(round2);
    let yield_percent = if let Some(paddy_kg) = normalized_paddy {
        if milled_rice_kg > paddy_kg + 1e-6 {
            return Err(CoreError::Validation(format!(
                "น้ำหนักข้าวสาร ({:.2} กก.) มากกว่าน้ำหนักข้าวเปลือกที่รับฝาก ({:.2} กก.) กรุณาตรวจสอบตัวเลข",
                milled_rice_kg, paddy_kg
            )));
        }
        Some(round2((milled_rice_kg / paddy_kg) * 100.0))
    } else {
        None
    };

    let remaining_pickup_kg = round2((milled_rice_kg - picked_up_kg).max(0.0));
    let remaining_pickup_bags = input
        .milled_rice_bags
        .map(|mb| mb.saturating_sub(input.picked_up_bags));

    let is_fully_picked_up = if milled_rice_kg > 0.0 {
        remaining_pickup_kg <= 1e-6
            && remaining_pickup_bags.map(|b| b == 0).unwrap_or(true)
    } else if let Some(rem_bags) = remaining_pickup_bags {
        input.milled_rice_bags.unwrap_or(0) > 0 && rem_bags == 0
    } else {
        false
    };

    let fee_out = calculate_custom_milling_fee(&input.fee_input)?;

    Ok(CustomMillingOrderSummaryOutput {
        paddy_weight_kg: normalized_paddy,
        milled_rice_kg,
        milled_rice_bags: input.milled_rice_bags,
        picked_up_kg,
        picked_up_bags: input.picked_up_bags,
        remaining_pickup_kg,
        remaining_pickup_bags,
        is_fully_picked_up,
        yield_percent,
        service_fee: fee_out.service_fee,
        mill_retains_byproducts: fee_out.mill_retains_byproducts,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomMillingRunOrderOutputInput {
    pub paddy_bags: u32,
    pub paddy_weight_kg: Option<f64>,
    pub milled_rice_kg: f64,
    pub milled_rice_bags: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomMillingRunByproductInput {
    pub kind: ByproductKind,
    pub quantity_kg: f64,
    pub belongs_to_mill: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomMillingRunSummaryOutput {
    pub order_count: usize,
    pub total_paddy_bags: u32,
    pub weighed_paddy_kg: f64,
    pub all_orders_weighed: bool,
    pub total_milled_rice_kg: f64,
    pub total_milled_rice_bags: u32,
    pub total_byproducts_kg: f64,
    pub mill_byproducts_kg: f64,
    pub customer_byproducts_kg: f64,
    pub total_output_kg: f64,
    pub milled_rice_yield_percent: Option<f64>,
    pub total_yield_percent: Option<f64>,
    pub loss_kg: Option<f64>,
    pub loss_percent: Option<f64>,
}

pub fn calculate_custom_milling_run_summary(
    orders: &[CustomMillingRunOrderOutputInput],
    byproducts: &[CustomMillingRunByproductInput],
) -> CoreResult<CustomMillingRunSummaryOutput> {
    if orders.is_empty() {
        return Err(CoreError::Validation(
            "รอบสีข้าวต้องมีใบฝากอย่างน้อย 1 รายการ".into(),
        ));
    }

    let mut total_paddy_bags: u32 = 0;
    let mut weighed_paddy_kg = 0.0;
    let mut all_orders_weighed = true;
    let mut total_milled_rice_kg = 0.0;
    let mut total_milled_rice_bags: u32 = 0;

    for ord in orders {
        if ord.paddy_bags == 0 {
            return Err(CoreError::Validation(
                "จำนวนถุงข้าวเปลือกในแต่ละใบฝากต้องมากกว่า 0 ถุง".into(),
            ));
        }
        if !ord.milled_rice_kg.is_finite() || ord.milled_rice_kg < 0.0 {
            return Err(CoreError::Validation(
                "น้ำหนักข้าวสารต้องเป็นตัวเลขที่ไม่ติดลบ".into(),
            ));
        }
        total_paddy_bags = total_paddy_bags.saturating_add(ord.paddy_bags);
        total_milled_rice_kg += ord.milled_rice_kg;
        total_milled_rice_bags = total_milled_rice_bags.saturating_add(ord.milled_rice_bags);

        match ord.paddy_weight_kg {
            Some(w) if !w.is_finite() || w < 0.0 => {
                return Err(CoreError::Validation(
                    "น้ำหนักข้าวเปลือกต้องเป็นตัวเลขที่ไม่ติดลบ".into(),
                ));
            }
            Some(w) if w > 0.0 => {
                weighed_paddy_kg += w;
            }
            _ => {
                all_orders_weighed = false;
            }
        }
    }

    let mut total_byproducts_kg = 0.0;
    let mut mill_byproducts_kg = 0.0;
    let mut customer_byproducts_kg = 0.0;

    for bp in byproducts {
        if !bp.quantity_kg.is_finite() || bp.quantity_kg < 0.0 {
            return Err(CoreError::Validation(
                "น้ำหนักผลพลอยได้ต้องเป็นตัวเลขที่ไม่ติดลบ".into(),
            ));
        }
        total_byproducts_kg += bp.quantity_kg;
        if bp.belongs_to_mill {
            mill_byproducts_kg += bp.quantity_kg;
        } else {
            customer_byproducts_kg += bp.quantity_kg;
        }
    }

    let weighed_paddy_kg = round2(weighed_paddy_kg);
    let total_milled_rice_kg = round2(total_milled_rice_kg);
    let total_byproducts_kg = round2(total_byproducts_kg);
    let mill_byproducts_kg = round2(mill_byproducts_kg);
    let customer_byproducts_kg = round2(customer_byproducts_kg);
    let total_output_kg = round2(total_milled_rice_kg + total_byproducts_kg);

    let (milled_rice_yield_percent, total_yield_percent, loss_kg, loss_percent) =
        if all_orders_weighed && weighed_paddy_kg > 0.0 {
            if total_output_kg > weighed_paddy_kg + 1e-6 {
                return Err(CoreError::Validation(format!(
                    "น้ำหนักผลผลิตรวมของรอบสี ({:.2} กก.) มากกว่าน้ำหนักข้าวเปลือกรวม ({:.2} กก.) กรุณาตรวจสอบตัวเลข",
                    total_output_kg, weighed_paddy_kg
                )));
            }
            let loss = round2((weighed_paddy_kg - total_output_kg).max(0.0));
            (
                Some(round2((total_milled_rice_kg / weighed_paddy_kg) * 100.0)),
                Some(round2((total_output_kg / weighed_paddy_kg) * 100.0)),
                Some(loss),
                Some(round2((loss / weighed_paddy_kg) * 100.0)),
            )
        } else {
            (None, None, None, None)
        };

    Ok(CustomMillingRunSummaryOutput {
        order_count: orders.len(),
        total_paddy_bags,
        weighed_paddy_kg,
        all_orders_weighed,
        total_milled_rice_kg,
        total_milled_rice_bags,
        total_byproducts_kg,
        mill_byproducts_kg,
        customer_byproducts_kg,
        total_output_kg,
        milled_rice_yield_percent,
        total_yield_percent,
        loss_kg,
        loss_percent,
    })
}

/// Mask a customer phone number for PDPA compliance on public status screens.
/// Examples:
/// - `"081-234-5678"` / `"0812345678"` -> `"081-XXX-5678"`
/// - `"02-123-4567"` -> `"02-XXX-4567"`
/// - `"+66812345678"` -> `"+66-XXX-5678"`
/// - Short numbers (< 4 digits) -> `"***"` (empty input -> `""`)
pub fn mask_phone_pdpa(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    let has_plus = trimmed.starts_with('+');
    let digits: String = trimmed.chars().filter(|c| c.is_ascii_digit()).collect();
    let len = digits.len();

    if len < 4 {
        return "***".to_string();
    }
    if len <= 6 {
        return format!("XXX-{}", &digits[len - 2..]);
    }
    if len <= 8 {
        return format!("{}-XXX-{}", &digits[..2], &digits[len - 3..]);
    }
    if len == 9 {
        return format!("{}-XXX-{}", &digits[..2], &digits[len - 4..]);
    }
    if len == 10 {
        return format!("{}-XXX-{}", &digits[..3], &digits[len - 4..]);
    }

    // International / >10 digits (e.g., +66812345678)
    let prefix = if has_plus {
        format!("+{}", &digits[..2])
    } else {
        digits[..3].to_string()
    };
    format!("{prefix}-XXX-{}", &digits[len - 4..])
}

/// Format a custom milling order code:
/// - Offline / no station: `CM-256912-0001`
/// - Online with station `S1`: `CM-S1-256912-0001`
pub fn format_custom_milling_order_no(
    prefix: &str,
    station_code: Option<&str>,
    buddhist_year_month: &str,
    seq: u32,
) -> CoreResult<String> {
    let clean_prefix = prefix.trim().to_uppercase();
    let ym = buddhist_year_month.trim();
    if clean_prefix.is_empty() {
        return Err(CoreError::Validation("รหัสนำหน้าใบฝากสีต้องไม่ว่าง".into()));
    }
    if ym.len() != 6 || !ym.chars().all(|c| c.is_ascii_digit()) {
        return Err(CoreError::Validation(
            "รหัสปีเดือน พ.ศ. ต้องเป็นตัวเลข 6 หลัก (เช่น 256912)".into(),
        ));
    }
    if seq == 0 {
        return Err(CoreError::Validation("เลขลำดับเอกสารต้องมากกว่า 0".into()));
    }

    let station = station_code
        .map(|s| s.trim().to_uppercase())
        .filter(|s| !s.is_empty());

    Ok(match station {
        Some(st) => format!("{clean_prefix}-{st}-{ym}-{seq:04}"),
        None => format!("{clean_prefix}-{ym}-{seq:04}"),
    })
}

/// Format a per-bag tag code, e.g. `CM-S1-256912-0001-01/05`.
pub fn format_bag_tag_code(order_no: &str, bag_index: u32, bag_total: u32) -> CoreResult<String> {
    let order = order_no.trim().to_uppercase();
    if order.is_empty() {
        return Err(CoreError::Validation("เลขที่ใบฝากสีต้องไม่ว่าง".into()));
    }
    if bag_total == 0 {
        return Err(CoreError::Validation(
            "จำนวนถุงทั้งหมดต้องมากกว่า 0 ถุง".into(),
        ));
    }
    if bag_index == 0 || bag_index > bag_total {
        return Err(CoreError::Validation(format!(
            "ลำดับถุง ({bag_index}) ต้องอยู่ระหว่าง 1 ถึง {bag_total}"
        )));
    }

    let width = bag_total.to_string().len().max(2);
    Ok(format!(
        "{order}-{bag_index:0width$}/{bag_total:0width$}"
    ))
}

/// Build the Dual-Mode QR URL printed on the customer deposit receipt:
/// `<base_url>/q/<public_token>`
pub fn build_order_qr_url(base_url: &str, public_token: &str) -> CoreResult<String> {
    let base = base_url.trim().trim_end_matches('/');
    let token = public_token.trim();
    if token.is_empty() {
        return Err(CoreError::Validation("public_token ต้องไม่ว่าง".into()));
    }
    if base.is_empty() {
        Ok(format!("/q/{token}"))
    } else {
        Ok(format!("{base}/q/{token}"))
    }
}

/// Build the bag-tag QR payload printed on each bag sticker:
/// `CMBAG:<bag_tag_code>`
pub fn build_bag_tag_qr_payload(bag_tag_code: &str) -> CoreResult<String> {
    let tag = bag_tag_code.trim().to_uppercase();
    if tag.is_empty() {
        return Err(CoreError::Validation("รหัส Tag ถุงข้าวต้องไม่ว่าง".into()));
    }
    Ok(format!("CMBAG:{tag}"))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ParsedCustomMillingQr {
    OrderStatus {
        public_token: String,
    },
    OrderCode {
        order_no: String,
    },
    BagTag {
        bag_tag_code: String,
        order_no: String,
        bag_index: u32,
        bag_total: u32,
    },
}

fn try_parse_bag_tag_body(body: &str) -> Option<ParsedCustomMillingQr> {
    let trimmed = body.trim().to_uppercase();
    let (left, total_str) = trimmed.rsplit_once('/')?;
    let (order_no, idx_str) = left.rsplit_once('-')?;

    if order_no.is_empty()
        || idx_str.is_empty()
        || total_str.is_empty()
        || !idx_str.chars().all(|c| c.is_ascii_digit())
        || !total_str.chars().all(|c| c.is_ascii_digit())
    {
        return None;
    }

    let bag_index = idx_str.parse::<u32>().ok()?;
    let bag_total = total_str.parse::<u32>().ok()?;
    if bag_total == 0 || bag_index == 0 || bag_index > bag_total {
        return None;
    }

    let width = bag_total.to_string().len().max(2);
    let normalized = format!("{order_no}-{bag_index:0width$}/{bag_total:0width$}");

    Some(ParsedCustomMillingQr::BagTag {
        bag_tag_code: normalized,
        order_no: order_no.to_string(),
        bag_index,
        bag_total,
    })
}

/// Parse a scanned QR/barcode string from either a camera or USB keyboard-wedge scanner:
/// 1. `CMBAG:CM-S1-256912-0001-01/05` -> `BagTag`
/// 2. `https://mill.example.com/q/<token>` or `/q/<token>` -> `OrderStatus`
/// 3. Direct bag tag `CM-S1-256912-0001-01/05` -> `BagTag`
/// 4. Direct order number `CM-...` -> `OrderCode`
pub fn parse_custom_milling_qr(raw: &str) -> CoreResult<ParsedCustomMillingQr> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(CoreError::Validation("ไม่พบข้อมูลรหัส QR / บาร์โค้ด".into()));
    }

    // 1. CMBAG:<bag_tag_code>
    if trimmed.len() >= 6 && trimmed[..6].eq_ignore_ascii_case("CMBAG:") {
        let body = &trimmed[6..];
        return try_parse_bag_tag_body(body).ok_or_else(|| {
            CoreError::Validation(format!("รูปแบบรหัส Tag ถุงข้าวไม่ถูกต้อง: {trimmed}"))
        });
    }

    // 2. Dual-Mode URL containing /q/<public_token>
    let without_query = trimmed
        .split(['?', '#'])
        .next()
        .unwrap_or(trimmed)
        .trim_end_matches('/');
    if let Some((_, tail)) = without_query.rsplit_once("/q/") {
        let token = tail.trim();
        if !token.is_empty()
            && !token.contains('/')
            && token
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Ok(ParsedCustomMillingQr::OrderStatus {
                public_token: token.to_string(),
            });
        }
        return Err(CoreError::Validation(format!(
            "รหัส Token ใน QR ใบฝากสีไม่ถูกต้อง: {trimmed}"
        )));
    }

    // 3. Direct bag tag code without CMBAG: prefix
    if let Some(parsed) = try_parse_bag_tag_body(trimmed) {
        return Ok(parsed);
    }

    // 4. Direct order code (e.g. CM-256912-0001 or CM-S1-256912-0001)
    let upper = trimmed.to_uppercase();
    if upper.starts_with("CM-")
        && upper.len() >= 8
        && upper
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-')
    {
        return Ok(ParsedCustomMillingQr::OrderCode { order_no: upper });
    }

    Err(CoreError::Validation(format!(
        "ไม่รู้จักรูปแบบรหัส QR / บาร์โค้ดฝากสีข้าว: {trimmed}"
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_order_state_machine_transitions() {
        use CustomMillingOrderStatus::*;

        // Valid transitions
        assert!(validate_order_transition(Queued, Milling).is_ok());
        assert!(validate_order_transition(Queued, Voided).is_ok());
        assert!(validate_order_transition(Milling, Ready).is_ok());
        assert!(validate_order_transition(Milling, Voided).is_ok());
        assert!(validate_order_transition(Ready, PartialPickup).is_ok());
        assert!(validate_order_transition(Ready, PickedUp).is_ok());
        assert!(validate_order_transition(Ready, Voided).is_ok());
        assert!(validate_order_transition(PartialPickup, PartialPickup).is_ok());
        assert!(validate_order_transition(PartialPickup, PickedUp).is_ok());
        assert!(validate_order_transition(PartialPickup, Voided).is_ok());
        assert!(validate_order_transition(PickedUp, Voided).is_ok());

        // Invalid / skipped / backwards transitions
        assert!(validate_order_transition(Queued, Ready).is_err());
        assert!(validate_order_transition(Queued, PickedUp).is_err());
        assert!(validate_order_transition(Milling, Queued).is_err());
        assert!(validate_order_transition(Milling, PickedUp).is_err());
        assert!(validate_order_transition(Ready, Queued).is_err());
        assert!(validate_order_transition(Ready, Milling).is_err());
        assert!(validate_order_transition(PickedUp, Queued).is_err());
        assert!(validate_order_transition(PickedUp, Ready).is_err());
        assert!(validate_order_transition(PickedUp, PartialPickup).is_err());
        assert!(validate_order_transition(Voided, Queued).is_err());
        assert!(validate_order_transition(Voided, Voided).is_err());
    }

    #[test]
    fn test_bag_and_run_state_machine_transitions() {
        use CustomMillingBagStatus as Bag;
        use CustomMillingRunStatus as Run;

        // Bag valid
        assert!(validate_bag_transition(Bag::Waiting, Bag::Scanned).is_ok());
        assert!(validate_bag_transition(Bag::Waiting, Bag::Voided).is_ok());
        assert!(validate_bag_transition(Bag::Scanned, Bag::Milled).is_ok());
        assert!(validate_bag_transition(Bag::Scanned, Bag::Voided).is_ok());
        assert!(validate_bag_transition(Bag::Milled, Bag::Voided).is_ok());

        // Bag invalid (including duplicate scan)
        assert!(validate_bag_transition(Bag::Scanned, Bag::Scanned).is_err());
        assert!(validate_bag_transition(Bag::Waiting, Bag::Milled).is_err());
        assert!(validate_bag_transition(Bag::Milled, Bag::Scanned).is_err());
        assert!(validate_bag_transition(Bag::Voided, Bag::Waiting).is_err());

        // Run valid
        assert!(validate_run_transition(Run::Open, Run::Completed).is_ok());
        assert!(validate_run_transition(Run::Open, Run::Voided).is_ok());
        assert!(validate_run_transition(Run::Completed, Run::Voided).is_ok());

        // Run invalid
        assert!(validate_run_transition(Run::Completed, Run::Open).is_err());
        assert!(validate_run_transition(Run::Completed, Run::Completed).is_err());
        assert!(validate_run_transition(Run::Voided, Run::Open).is_err());
        assert!(validate_run_transition(Run::Voided, Run::Completed).is_err());
    }

    #[test]
    fn test_fee_calculation_all_modes() {
        // 1. Paid per kg (two decimals)
        let f1 = calculate_custom_milling_fee(&CustomMillingFeeInput {
            fee_mode: FeeMode::Paid,
            fee_unit: FeeUnit::PerKg,
            fee_rate: 1.75,
            basis_weight_kg: 123.5,
            bag_count: 5,
            rounding_mode: RoundingMode::TwoDecimals,
        })
        .unwrap();
        assert_eq!(f1.raw_fee, 216.13);
        assert_eq!(f1.service_fee, 216.13);
        assert!(!f1.mill_retains_byproducts);

        // 2. Paid per bag (whole baht)
        let f2 = calculate_custom_milling_fee(&CustomMillingFeeInput {
            fee_mode: FeeMode::Paid,
            fee_unit: FeeUnit::PerBag,
            fee_rate: 35.6,
            basis_weight_kg: 0.0,
            bag_count: 3,
            rounding_mode: RoundingMode::WholeBaht,
        })
        .unwrap();
        assert_eq!(f2.raw_fee, 106.8);
        assert_eq!(f2.service_fee, 107.0);

        // 3. Paid flat
        let f3 = calculate_custom_milling_fee(&CustomMillingFeeInput {
            fee_mode: FeeMode::Paid,
            fee_unit: FeeUnit::Flat,
            fee_rate: 150.0,
            basis_weight_kg: 0.0,
            bag_count: 4,
            rounding_mode: RoundingMode::TwoDecimals,
        })
        .unwrap();
        assert_eq!(f3.service_fee, 150.0);

        // 4. Byproduct exchange -> always 0 baht
        let f4 = calculate_custom_milling_fee(&CustomMillingFeeInput {
            fee_mode: FeeMode::ByproductExchange,
            fee_unit: FeeUnit::PerBag,
            fee_rate: 50.0,
            basis_weight_kg: 200.0,
            bag_count: 5,
            rounding_mode: RoundingMode::TwoDecimals,
        })
        .unwrap();
        assert_eq!(f4.service_fee, 0.0);
        assert!(f4.mill_retains_byproducts);

        // 5. Reject negative / NaN
        assert!(calculate_custom_milling_fee(&CustomMillingFeeInput {
            fee_mode: FeeMode::Paid,
            fee_unit: FeeUnit::Flat,
            fee_rate: -10.0,
            basis_weight_kg: 0.0,
            bag_count: 1,
            rounding_mode: RoundingMode::TwoDecimals,
        })
        .is_err());
        assert!(calculate_custom_milling_fee(&CustomMillingFeeInput {
            fee_mode: FeeMode::Paid,
            fee_unit: FeeUnit::PerKg,
            fee_rate: 2.0,
            basis_weight_kg: f64::NAN,
            bag_count: 1,
            rounding_mode: RoundingMode::TwoDecimals,
        })
        .is_err());
    }

    #[test]
    fn test_order_summary_with_and_without_paddy_weight() {
        // With paddy weight + partial pickup
        let s1 = calculate_custom_milling_order_summary(&CustomMillingOrderSummaryInput {
            paddy_weight_kg: Some(250.0),
            paddy_bags: 5,
            milled_rice_kg: 162.5,
            milled_rice_bags: Some(4),
            picked_up_kg: 80.0,
            picked_up_bags: 2,
            fee_input: CustomMillingFeeInput {
                fee_mode: FeeMode::Paid,
                fee_unit: FeeUnit::PerBag,
                fee_rate: 40.0,
                basis_weight_kg: 250.0,
                bag_count: 5,
                rounding_mode: RoundingMode::TwoDecimals,
            },
        })
        .unwrap();

        assert_eq!(s1.yield_percent, Some(65.0));
        assert_eq!(s1.remaining_pickup_kg, 82.5);
        assert_eq!(s1.remaining_pickup_bags, Some(2));
        assert!(!s1.is_fully_picked_up);
        assert_eq!(s1.service_fee, 200.0);

        // Without paddy weight + full pickup + byproduct exchange
        let s2 = calculate_custom_milling_order_summary(&CustomMillingOrderSummaryInput {
            paddy_weight_kg: None,
            paddy_bags: 3,
            milled_rice_kg: 90.0,
            milled_rice_bags: Some(2),
            picked_up_kg: 90.0,
            picked_up_bags: 2,
            fee_input: CustomMillingFeeInput {
                fee_mode: FeeMode::ByproductExchange,
                fee_unit: FeeUnit::Flat,
                fee_rate: 0.0,
                basis_weight_kg: 0.0,
                bag_count: 3,
                rounding_mode: RoundingMode::TwoDecimals,
            },
        })
        .unwrap();

        assert_eq!(s2.yield_percent, None);
        assert_eq!(s2.remaining_pickup_kg, 0.0);
        assert_eq!(s2.remaining_pickup_bags, Some(0));
        assert!(s2.is_fully_picked_up);
        assert_eq!(s2.service_fee, 0.0);
        assert!(s2.mill_retains_byproducts);

        // Reject milled rice > paddy weight
        assert!(calculate_custom_milling_order_summary(&CustomMillingOrderSummaryInput {
            paddy_weight_kg: Some(100.0),
            paddy_bags: 2,
            milled_rice_kg: 120.0,
            milled_rice_bags: None,
            picked_up_kg: 0.0,
            picked_up_bags: 0,
            fee_input: CustomMillingFeeInput {
                fee_mode: FeeMode::ByproductExchange,
                fee_unit: FeeUnit::Flat,
                fee_rate: 0.0,
                basis_weight_kg: 0.0,
                bag_count: 2,
                rounding_mode: RoundingMode::TwoDecimals,
            },
        })
        .is_err());

        // Reject picked up > milled rice
        assert!(calculate_custom_milling_order_summary(&CustomMillingOrderSummaryInput {
            paddy_weight_kg: None,
            paddy_bags: 2,
            milled_rice_kg: 60.0,
            milled_rice_bags: Some(2),
            picked_up_kg: 65.0,
            picked_up_bags: 2,
            fee_input: CustomMillingFeeInput {
                fee_mode: FeeMode::ByproductExchange,
                fee_unit: FeeUnit::Flat,
                fee_rate: 0.0,
                basis_weight_kg: 0.0,
                bag_count: 2,
                rounding_mode: RoundingMode::TwoDecimals,
            },
        })
        .is_err());
    }

    #[test]
    fn test_run_summary_weighed_and_unweighed() {
        let orders = vec![
            CustomMillingRunOrderOutputInput {
                paddy_bags: 5,
                paddy_weight_kg: Some(250.0),
                milled_rice_kg: 160.0,
                milled_rice_bags: 4,
            },
            CustomMillingRunOrderOutputInput {
                paddy_bags: 5,
                paddy_weight_kg: Some(250.0),
                milled_rice_kg: 165.0,
                milled_rice_bags: 4,
            },
        ];
        let byproducts = vec![
            CustomMillingRunByproductInput {
                kind: ByproductKind::FineBran,
                quantity_kg: 40.0,
                belongs_to_mill: true,
            },
            CustomMillingRunByproductInput {
                kind: ByproductKind::BrokenRice,
                quantity_kg: 25.0,
                belongs_to_mill: true,
            },
            CustomMillingRunByproductInput {
                kind: ByproductKind::Husk,
                quantity_kg: 95.0,
                belongs_to_mill: true,
            },
        ];

        let summary = calculate_custom_milling_run_summary(&orders, &byproducts).unwrap();
        assert_eq!(summary.order_count, 2);
        assert_eq!(summary.total_paddy_bags, 10);
        assert_eq!(summary.weighed_paddy_kg, 500.0);
        assert!(summary.all_orders_weighed);
        assert_eq!(summary.total_milled_rice_kg, 325.0);
        assert_eq!(summary.total_byproducts_kg, 160.0);
        assert_eq!(summary.mill_byproducts_kg, 160.0);
        assert_eq!(summary.total_output_kg, 485.0);
        assert_eq!(summary.milled_rice_yield_percent, Some(65.0));
        assert_eq!(summary.total_yield_percent, Some(97.0));
        assert_eq!(summary.loss_kg, Some(15.0));
        assert_eq!(summary.loss_percent, Some(3.0));

        // When one order has no paddy weight, yield % is None
        let mixed_orders = vec![
            orders[0].clone(),
            CustomMillingRunOrderOutputInput {
                paddy_bags: 3,
                paddy_weight_kg: None,
                milled_rice_kg: 90.0,
                milled_rice_bags: 2,
            },
        ];
        let unweighed = calculate_custom_milling_run_summary(&mixed_orders, &byproducts).unwrap();
        assert!(!unweighed.all_orders_weighed);
        assert_eq!(unweighed.milled_rice_yield_percent, None);
        assert_eq!(unweighed.total_yield_percent, None);
        assert_eq!(unweighed.loss_kg, None);
    }

    #[test]
    fn test_pdpa_phone_masking() {
        assert_eq!(mask_phone_pdpa("081-234-5678"), "081-XXX-5678");
        assert_eq!(mask_phone_pdpa("0812345678"), "081-XXX-5678");
        assert_eq!(mask_phone_pdpa("081 234 5678"), "081-XXX-5678");
        assert_eq!(mask_phone_pdpa("02-123-4567"), "02-XXX-4567");
        assert_eq!(mask_phone_pdpa("+66812345678"), "+66-XXX-5678");
        assert_eq!(mask_phone_pdpa("12345678"), "12-XXX-678");
        assert_eq!(mask_phone_pdpa("12345"), "XXX-45");
        assert_eq!(mask_phone_pdpa("123"), "***");
        assert_eq!(mask_phone_pdpa("   "), "");
    }

    #[test]
    fn test_code_formatting_and_qr_parsing() {
        let order_no = format_custom_milling_order_no("cm", Some("s1"), "256912", 1).unwrap();
        assert_eq!(order_no, "CM-S1-256912-0001");

        let offline_no = format_custom_milling_order_no("CM", None, "256912", 42).unwrap();
        assert_eq!(offline_no, "CM-256912-0042");

        let tag = format_bag_tag_code(&order_no, 1, 5).unwrap();
        assert_eq!(tag, "CM-S1-256912-0001-01/05");

        // Invalid bag index rejected
        assert!(format_bag_tag_code(&order_no, 0, 5).is_err());
        assert!(format_bag_tag_code(&order_no, 6, 5).is_err());

        // CMBAG QR payload
        let bag_qr = build_bag_tag_qr_payload(&tag).unwrap();
        assert_eq!(bag_qr, "CMBAG:CM-S1-256912-0001-01/05");
        assert_eq!(
            parse_custom_milling_qr(&bag_qr).unwrap(),
            ParsedCustomMillingQr::BagTag {
                bag_tag_code: "CM-S1-256912-0001-01/05".into(),
                order_no: "CM-S1-256912-0001".into(),
                bag_index: 1,
                bag_total: 5,
            }
        );

        // Direct bag tag without prefix
        assert_eq!(
            parse_custom_milling_qr("cm-s1-256912-0001-03/05").unwrap(),
            ParsedCustomMillingQr::BagTag {
                bag_tag_code: "CM-S1-256912-0001-03/05".into(),
                order_no: "CM-S1-256912-0001".into(),
                bag_index: 3,
                bag_total: 5,
            }
        );

        // Dual-Mode Order QR URL
        let url = build_order_qr_url("https://mill.example.com/", "tok_abc123XYZ").unwrap();
        assert_eq!(url, "https://mill.example.com/q/tok_abc123XYZ");
        assert_eq!(
            parse_custom_milling_qr(&url).unwrap(),
            ParsedCustomMillingQr::OrderStatus {
                public_token: "tok_abc123XYZ".into(),
            }
        );
        assert_eq!(
            parse_custom_milling_qr("https://mill.example.com/q/tok_abc123XYZ?src=qr").unwrap(),
            ParsedCustomMillingQr::OrderStatus {
                public_token: "tok_abc123XYZ".into(),
            }
        );

        // Direct order code
        assert_eq!(
            parse_custom_milling_qr("CM-S1-256912-0001").unwrap(),
            ParsedCustomMillingQr::OrderCode {
                order_no: "CM-S1-256912-0001".into(),
            }
        );

        // Invalid QR payloads
        assert!(parse_custom_milling_qr("").is_err());
        assert!(parse_custom_milling_qr("CMBAG:INVALID").is_err());
        assert!(parse_custom_milling_qr("https://mill.example.com/q/").is_err());
        assert!(parse_custom_milling_qr("random-text").is_err());
    }
}
