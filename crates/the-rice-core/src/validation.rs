use chrono::NaiveDate;

use crate::calculator::{MoneyDeductMode, PriceUnit, WeightDeductMode};
use crate::error::{CoreError, CoreResult};
use crate::models::CompleteTicketRequest;

/// Validate a "YYYY-MM-DD" date string and return it as an inclusive lower bound
/// for RFC3339/ISO `created_at` queries.
pub fn parse_date_lower_bound(date_str: &str) -> CoreResult<String> {
    let trimmed = date_str.trim();
    NaiveDate::parse_from_str(trimmed, "%Y-%m-%d").map_err(|_| {
        CoreError::Validation(format!(
            "รูปแบบวันที่เริ่มต้นไม่ถูกต้อง ({trimmed}) ต้องเป็น YYYY-MM-DD"
        ))
    })?;
    Ok(trimmed.to_string())
}

/// Validate a "YYYY-MM-DD" date string and return the next calendar day "YYYY-MM-DD"
/// as an exclusive upper bound (`created_at < ?`) so B-Tree indexes on `created_at` are used.
pub fn parse_date_exclusive_upper_bound(date_str: &str) -> CoreResult<String> {
    let trimmed = date_str.trim();
    let date = NaiveDate::parse_from_str(trimmed, "%Y-%m-%d").map_err(|_| {
        CoreError::Validation(format!(
            "รูปแบบวันที่สิ้นสุดไม่ถูกต้อง ({trimmed}) ต้องเป็น YYYY-MM-DD"
        ))
    })?;
    let next_day = date
        .succ_opt()
        .ok_or_else(|| CoreError::Validation("วันที่สิ้นสุดเกินขอบเขตที่รองรับ".into()))?;
    Ok(next_day.format("%Y-%m-%d").to_string())
}

pub fn validate_transaction_type(tx_type: &str) -> CoreResult<()> {
    if tx_type != "buy" && tx_type != "sell" {
        return Err(CoreError::Validation(
            "ประเภทรายการต้องเป็น buy หรือ sell".into(),
        ));
    }
    Ok(())
}

pub fn validate_payment_method(method: &str) -> CoreResult<()> {
    if method != "cash" && method != "transfer" && method != "cheque" {
        return Err(CoreError::Validation(
            "กรุณาเลือกวิธีชำระเงินให้ถูกต้อง".into(),
        ));
    }
    Ok(())
}

pub fn validate_complete_ticket_request(
    req: &CompleteTicketRequest,
) -> CoreResult<(WeightDeductMode, PriceUnit, MoneyDeductMode)> {
    validate_transaction_type(&req.transaction_type)?;
    if req.license_plate.trim().is_empty() {
        return Err(CoreError::Validation("กรุณากรอกทะเบียนรถ".into()));
    }
    if req.company_name.trim().is_empty() || req.product_name.trim().is_empty() {
        return Err(CoreError::Validation("กรุณาเลือกบริษัทและสินค้า".into()));
    }
    if req.warehouse_id.is_none() {
        return Err(CoreError::Validation("กรุณาเลือกโกดัง / คลังสินค้า".into()));
    }

    let wd_mode = WeightDeductMode::from_str(&req.weight_deduct_mode)?;
    let p_unit = PriceUnit::from_str(&req.price_unit)?;
    let md_mode = MoneyDeductMode::from_str(&req.money_deduct_mode)?;
    Ok((wd_mode, p_unit, md_mode))
}

/// Normalize shorthand numeric queue input e.g. "1" -> "Q001", while preserving
/// explicit codes like "Q012" or station-prefixed codes like "S1-Q001".
pub fn normalize_queue_code_query(raw: &str) -> String {
    let trimmed = raw.trim();
    if !trimmed.is_empty() && trimmed.chars().all(|c| c.is_ascii_digit()) {
        if let Ok(n) = trimmed.parse::<u32>() {
            return format!("Q{:03}", n);
        }
    }
    let upper = trimmed.to_uppercase();
    // Accept a leading station prefix: `S1-Q001` normalizes to `Q001` so the
    // same queue code stays findable with or without the station stamp. Only a
    // `Q<1-3 digits>` tail after a short alphanumeric head is treated as a queue
    // code, so plates (`80-1234`) and ticket numbers (`BUY-256912-0001`) are
    // returned untouched.
    if let Some((head, tail)) = upper.rsplit_once('-') {
        if !head.is_empty()
            && head.len() <= 8
            && head.chars().all(|c| c.is_ascii_alphanumeric())
        {
            if let Some(digits) = tail.strip_prefix('Q') {
                if !digits.is_empty()
                    && digits.len() <= 3
                    && digits.chars().all(|c| c.is_ascii_digit())
                {
                    return format!("Q{:03}", digits.parse::<u32>().unwrap_or(0));
                }
            }
        }
    }
    upper
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn test_normalize_queue_code_query() {
        assert_eq!(normalize_queue_code_query("1"), "Q001");
        assert_eq!(normalize_queue_code_query(" 42 "), "Q042");
        assert_eq!(normalize_queue_code_query("q007"), "Q007");
        assert_eq!(normalize_queue_code_query("s1-q001"), "Q001");
        assert_eq!(normalize_queue_code_query("s12-q42"), "Q042");
        assert_eq!(normalize_queue_code_query("BUY-256912-0001"), "BUY-256912-0001");
        assert_eq!(normalize_queue_code_query("BUY-S1-256912-0001"), "BUY-S1-256912-0001");
        assert_eq!(normalize_queue_code_query("80-1234"), "80-1234");
        assert_eq!(normalize_queue_code_query("S1-"), "S1-");
        assert_eq!(normalize_queue_code_query("-Q001"), "-Q001");
    }

    #[test]
    fn test_transaction_type_and_payment_method_validation() {
        assert!(validate_transaction_type("buy").is_ok());
        assert!(validate_transaction_type("sell").is_ok());
        assert!(validate_transaction_type("transfer").is_err());

        assert!(validate_payment_method("cash").is_ok());
        assert!(validate_payment_method("transfer").is_ok());
        assert!(validate_payment_method("cheque").is_ok());
        assert!(validate_payment_method("crypto").is_err());
    }
}
