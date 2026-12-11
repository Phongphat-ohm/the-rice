use serde::{Deserialize, Serialize};

use crate::error::{CoreError, CoreResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WeightDeductMode {
    Percent,
    Kg,
}

impl WeightDeductMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Percent => "percent",
            Self::Kg => "kg",
        }
    }

    pub fn from_str(s: &str) -> CoreResult<Self> {
        match s {
            "percent" => Ok(Self::Percent),
            "kg" => Ok(Self::Kg),
            _ => Err(CoreError::Validation(format!(
                "Invalid weight_deduct_mode: {s}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PriceUnit {
    Kg,
    Ton,
}

impl PriceUnit {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Kg => "kg",
            Self::Ton => "ton",
        }
    }

    pub fn from_str(s: &str) -> CoreResult<Self> {
        match s {
            "kg" => Ok(Self::Kg),
            "ton" => Ok(Self::Ton),
            _ => Err(CoreError::Validation(format!("Invalid price_unit: {s}"))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MoneyDeductMode {
    Flat,
    PerTon,
}

impl MoneyDeductMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Flat => "flat",
            Self::PerTon => "per_ton",
        }
    }

    pub fn from_str(s: &str) -> CoreResult<Self> {
        match s {
            "flat" => Ok(Self::Flat),
            "per_ton" => Ok(Self::PerTon),
            _ => Err(CoreError::Validation(format!(
                "Invalid money_deduct_mode: {s}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoundingMode {
    TwoDecimals,
    WholeBaht,
}

impl RoundingMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::TwoDecimals => "two_decimals",
            Self::WholeBaht => "whole_baht",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "whole_baht" => Self::WholeBaht,
            _ => Self::TwoDecimals,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CalculationInput {
    pub weight_in: f64,
    pub weight_out: f64,
    pub weight_deduct_value: f64,
    pub weight_deduct_mode: WeightDeductMode,
    pub unit_price: f64,
    pub price_unit: PriceUnit,
    pub money_deduct_value: f64,
    pub money_deduct_mode: MoneyDeductMode,
    pub rounding_mode: RoundingMode,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CalculationOutput {
    pub net_weight: f64,
    pub weight_deduct_amount: f64,
    pub remaining_weight: f64,
    pub gross_amount: f64,
    pub money_deduct_amount: f64,
    pub net_amount: f64,
}

pub fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

pub fn calculate_ticket(input: &CalculationInput) -> CoreResult<CalculationOutput> {
    if !input.weight_in.is_finite() || input.weight_in < 0.0 {
        return Err(CoreError::Validation(
            "น้ำหนักเข้าต้องมากกว่าหรือเท่ากับ 0".into(),
        ));
    }
    if !input.weight_out.is_finite() || input.weight_out < 0.0 {
        return Err(CoreError::Validation(
            "น้ำหนักออกต้องมากกว่าหรือเท่ากับ 0".into(),
        ));
    }
    if !input.weight_deduct_value.is_finite() || input.weight_deduct_value < 0.0 {
        return Err(CoreError::Validation("ค่าหักน้ำหนักต้องไม่ติดลบ".into()));
    }
    if input.weight_deduct_mode == WeightDeductMode::Percent && input.weight_deduct_value > 100.0 {
        return Err(CoreError::Validation(
            "เปอร์เซ็นต์หักน้ำหนักต้องไม่เกิน 100%".into(),
        ));
    }
    if !input.unit_price.is_finite() || input.unit_price < 0.0 {
        return Err(CoreError::Validation("ราคาต้องไม่ติดลบ".into()));
    }
    if !input.money_deduct_value.is_finite() || input.money_deduct_value < 0.0 {
        return Err(CoreError::Validation("ค่าหักเงินต้องไม่ติดลบ".into()));
    }

    let net_weight = round2((input.weight_in - input.weight_out).abs());

    let raw_weight_deduct = match input.weight_deduct_mode {
        WeightDeductMode::Percent => net_weight * (input.weight_deduct_value / 100.0),
        WeightDeductMode::Kg => input.weight_deduct_value,
    };
    let weight_deduct_amount = round2(raw_weight_deduct.min(net_weight));

    let remaining_weight = round2((net_weight - weight_deduct_amount).max(0.0));

    let gross_amount = round2(match input.price_unit {
        PriceUnit::Kg => remaining_weight * input.unit_price,
        PriceUnit::Ton => (remaining_weight / 1000.0) * input.unit_price,
    });

    let money_deduct_amount = round2(match input.money_deduct_mode {
        MoneyDeductMode::Flat => input.money_deduct_value,
        MoneyDeductMode::PerTon => (remaining_weight / 1000.0) * input.money_deduct_value,
    });

    let raw_net_amount = (gross_amount - money_deduct_amount).max(0.0);
    let net_amount = match input.rounding_mode {
        RoundingMode::TwoDecimals => round2(raw_net_amount),
        RoundingMode::WholeBaht => raw_net_amount.round(),
    };

    Ok(CalculationOutput {
        net_weight,
        weight_deduct_amount,
        remaining_weight,
        gross_amount,
        money_deduct_amount,
        net_amount,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_buy_percent_deduct_per_ton_price() {
        let res = calculate_ticket(&CalculationInput {
            weight_in: 18500.0,
            weight_out: 8500.0,
            weight_deduct_value: 5.0,
            weight_deduct_mode: WeightDeductMode::Percent,
            unit_price: 12000.0,
            price_unit: PriceUnit::Ton,
            money_deduct_value: 100.0,
            money_deduct_mode: MoneyDeductMode::PerTon,
            rounding_mode: RoundingMode::TwoDecimals,
        })
        .unwrap();

        assert_eq!(res.net_weight, 10000.0);
        assert_eq!(res.weight_deduct_amount, 500.0);
        assert_eq!(res.remaining_weight, 9500.0);
        assert_eq!(res.gross_amount, 114000.0);
        assert_eq!(res.money_deduct_amount, 950.0);
        assert_eq!(res.net_amount, 113050.0);
    }

    #[test]
    fn test_sell_kg_deduct_and_per_kg_price_whole_baht() {
        let res = calculate_ticket(&CalculationInput {
            weight_in: 6000.0,
            weight_out: 16250.0,
            weight_deduct_value: 50.0,
            weight_deduct_mode: WeightDeductMode::Kg,
            unit_price: 24.33,
            price_unit: PriceUnit::Kg,
            money_deduct_value: 50.40,
            money_deduct_mode: MoneyDeductMode::Flat,
            rounding_mode: RoundingMode::WholeBaht,
        })
        .unwrap();

        assert_eq!(res.net_weight, 10250.0);
        assert_eq!(res.weight_deduct_amount, 50.0);
        assert_eq!(res.remaining_weight, 10200.0);
        assert_eq!(res.gross_amount, 248166.0);
        assert_eq!(res.money_deduct_amount, 50.4);
        assert_eq!(res.net_amount, 248116.0);
    }

    #[test]
    fn test_all_mode_combinations_and_rounding() {
        // Percent + Kg + Flat + TwoDecimals
        let r1 = calculate_ticket(&CalculationInput {
            weight_in: 5000.0,
            weight_out: 2000.0,
            weight_deduct_value: 2.5,
            weight_deduct_mode: WeightDeductMode::Percent,
            unit_price: 15.5,
            price_unit: PriceUnit::Kg,
            money_deduct_value: 120.25,
            money_deduct_mode: MoneyDeductMode::Flat,
            rounding_mode: RoundingMode::TwoDecimals,
        })
        .unwrap();
        assert_eq!(r1.net_weight, 3000.0);
        assert_eq!(r1.weight_deduct_amount, 75.0);
        assert_eq!(r1.remaining_weight, 2925.0);
        assert_eq!(r1.gross_amount, 45337.5);
        assert_eq!(r1.money_deduct_amount, 120.25);
        assert_eq!(r1.net_amount, 45217.25);

        // Kg + Ton + PerTon + WholeBaht
        let r2 = calculate_ticket(&CalculationInput {
            weight_in: 15000.0,
            weight_out: 5000.0,
            weight_deduct_value: 123.0,
            weight_deduct_mode: WeightDeductMode::Kg,
            unit_price: 11250.0,
            price_unit: PriceUnit::Ton,
            money_deduct_value: 75.0,
            money_deduct_mode: MoneyDeductMode::PerTon,
            rounding_mode: RoundingMode::WholeBaht,
        })
        .unwrap();
        assert_eq!(r2.net_weight, 10000.0);
        assert_eq!(r2.weight_deduct_amount, 123.0);
        assert_eq!(r2.remaining_weight, 9877.0);
        assert_eq!(r2.gross_amount, 111116.25);
        assert_eq!(r2.money_deduct_amount, 740.78);
        assert_eq!(r2.net_amount, 110375.0);
    }

    #[test]
    fn test_clamping_when_deductions_exceed_totals() {
        // Weight deduction in kg > net_weight clamps remaining_weight to 0
        let r_wt = calculate_ticket(&CalculationInput {
            weight_in: 2000.0,
            weight_out: 1500.0,
            weight_deduct_value: 999.0,
            weight_deduct_mode: WeightDeductMode::Kg,
            unit_price: 15.0,
            price_unit: PriceUnit::Kg,
            money_deduct_value: 0.0,
            money_deduct_mode: MoneyDeductMode::Flat,
            rounding_mode: RoundingMode::TwoDecimals,
        })
        .unwrap();
        assert_eq!(r_wt.net_weight, 500.0);
        assert_eq!(r_wt.weight_deduct_amount, 500.0);
        assert_eq!(r_wt.remaining_weight, 0.0);
        assert_eq!(r_wt.net_amount, 0.0);

        // Money deduction > gross_amount clamps net_amount to 0
        let r_money = calculate_ticket(&CalculationInput {
            weight_in: 2000.0,
            weight_out: 1000.0,
            weight_deduct_value: 0.0,
            weight_deduct_mode: WeightDeductMode::Kg,
            unit_price: 5.0,
            price_unit: PriceUnit::Kg,
            money_deduct_value: 99999.0,
            money_deduct_mode: MoneyDeductMode::Flat,
            rounding_mode: RoundingMode::TwoDecimals,
        })
        .unwrap();
        assert_eq!(r_money.gross_amount, 5000.0);
        assert_eq!(r_money.net_amount, 0.0);
    }

    #[test]
    fn test_reject_invalid_inputs() {
        let base = CalculationInput {
            weight_in: 1000.0,
            weight_out: 500.0,
            weight_deduct_value: 0.0,
            weight_deduct_mode: WeightDeductMode::Percent,
            unit_price: 10.0,
            price_unit: PriceUnit::Kg,
            money_deduct_value: 0.0,
            money_deduct_mode: MoneyDeductMode::Flat,
            rounding_mode: RoundingMode::TwoDecimals,
        };

        assert!(calculate_ticket(&CalculationInput {
            weight_deduct_value: 150.0,
            ..base.clone()
        })
        .is_err());
        assert!(calculate_ticket(&CalculationInput {
            weight_in: -1.0,
            ..base.clone()
        })
        .is_err());
        assert!(calculate_ticket(&CalculationInput {
            weight_out: f64::NAN,
            ..base.clone()
        })
        .is_err());
        assert!(calculate_ticket(&CalculationInput {
            unit_price: f64::INFINITY,
            ..base.clone()
        })
        .is_err());
        assert!(calculate_ticket(&CalculationInput {
            money_deduct_value: -10.0,
            ..base
        })
        .is_err());
    }
}
