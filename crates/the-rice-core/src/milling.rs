use crate::error::{CoreError, CoreResult};

#[derive(Debug, Clone)]
pub struct MillingOutputCalcInput {
    pub product_category: String,
    pub quantity_kg: f64,
}

#[derive(Debug, Clone)]
pub struct MillingCalcResult {
    pub total_input_kg: f64,
    pub total_output_kg: f64,
    pub milled_rice_kg: f64,
    pub loss_kg: f64,
    pub loss_percent: f64,
    pub yield_percent: f64,
    pub milled_rice_percent: f64,
    pub row_yield_percents: Vec<f64>,
}

pub fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

pub fn calculate_milling(
    total_input_kg: f64,
    outputs: &[MillingOutputCalcInput],
) -> CoreResult<MillingCalcResult> {
    if !total_input_kg.is_finite() || total_input_kg <= 0.0 {
        return Err(CoreError::Validation(
            "น้ำหนักข้าวเปลือกที่เบิกเข้าสีต้องมากกว่า 0 กก.".into(),
        ));
    }
    if outputs.is_empty() {
        return Err(CoreError::Validation(
            "กรุณาระบุรายการผลผลิตที่ได้หลังสีอย่างน้อย 1 รายการ".into(),
        ));
    }

    let mut total_output_kg = 0.0;
    let mut milled_rice_kg = 0.0;
    let mut row_yield_percents = Vec::with_capacity(outputs.len());

    for item in outputs {
        if !item.quantity_kg.is_finite() || item.quantity_kg <= 0.0 {
            return Err(CoreError::Validation(
                "น้ำหนักผลผลิตทุกรายการต้องมากกว่า 0 กก.".into(),
            ));
        }
        total_output_kg += item.quantity_kg;
        if item.product_category == "milled_rice" {
            milled_rice_kg += item.quantity_kg;
        }
        row_yield_percents.push(round2((item.quantity_kg / total_input_kg) * 100.0));
    }

    let total_input_kg = round2(total_input_kg);
    let total_output_kg = round2(total_output_kg);
    let milled_rice_kg = round2(milled_rice_kg);

    if total_output_kg > total_input_kg + 1e-6 {
        return Err(CoreError::Validation(format!(
            "น้ำหนักผลผลิตรวม ({:.2} กก.) มากกว่าน้ำหนักข้าวเปลือกที่เบิกเข้าสี ({:.2} กก.) กรุณาตรวจสอบตัวเลข",
            total_output_kg, total_input_kg
        )));
    }

    let loss_kg = round2((total_input_kg - total_output_kg).max(0.0));
    let loss_percent = round2((loss_kg / total_input_kg) * 100.0);
    let yield_percent = round2((total_output_kg / total_input_kg) * 100.0);
    let milled_rice_percent = round2((milled_rice_kg / total_input_kg) * 100.0);

    Ok(MillingCalcResult {
        total_input_kg,
        total_output_kg,
        milled_rice_kg,
        loss_kg,
        loss_percent,
        yield_percent,
        milled_rice_percent,
        row_yield_percents,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calculates_standard_milling_yield_and_loss() {
        let outputs = vec![
            MillingOutputCalcInput {
                product_category: "milled_rice".into(),
                quantity_kg: 620.0,
            },
            MillingOutputCalcInput {
                product_category: "broken_rice".into(),
                quantity_kg: 50.0,
            },
            MillingOutputCalcInput {
                product_category: "bran".into(),
                quantity_kg: 70.0,
            },
            MillingOutputCalcInput {
                product_category: "bran".into(),
                quantity_kg: 30.0,
            },
            MillingOutputCalcInput {
                product_category: "husk".into(),
                quantity_kg: 200.0,
            },
        ];

        let res = calculate_milling(1000.0, &outputs).expect("should calculate");
        assert_eq!(res.total_input_kg, 1000.0);
        assert_eq!(res.total_output_kg, 970.0);
        assert_eq!(res.milled_rice_kg, 620.0);
        assert_eq!(res.loss_kg, 30.0);
        assert_eq!(res.loss_percent, 3.0);
        assert_eq!(res.yield_percent, 97.0);
        assert_eq!(res.milled_rice_percent, 62.0);
        assert_eq!(res.row_yield_percents, vec![62.0, 5.0, 7.0, 3.0, 20.0]);
    }

    #[test]
    fn rejects_output_exceeding_input() {
        let outputs = vec![MillingOutputCalcInput {
            product_category: "milled_rice".into(),
            quantity_kg: 1050.0,
        }];
        let err = calculate_milling(1000.0, &outputs).unwrap_err();
        assert!(err.to_string().contains("มากกว่าน้ำหนักข้าวเปลือก"));
    }

    #[test]
    fn rejects_empty_or_non_positive_values() {
        assert!(calculate_milling(1000.0, &[]).is_err());
        assert!(calculate_milling(
            0.0,
            &[MillingOutputCalcInput {
                product_category: "milled_rice".into(),
                quantity_kg: 10.0
            }]
        )
        .is_err());
        assert!(calculate_milling(
            100.0,
            &[MillingOutputCalcInput {
                product_category: "milled_rice".into(),
                quantity_kg: -5.0
            }]
        )
        .is_err());
        assert!(calculate_milling(
            f64::NAN,
            &[MillingOutputCalcInput {
                product_category: "milled_rice".into(),
                quantity_kg: 10.0
            }]
        )
        .is_err());
    }
}
