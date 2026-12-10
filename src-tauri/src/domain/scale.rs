use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct ScaleReading {
    pub weight_kg: Option<f64>,
    pub stable: bool,
    pub source: String,
}

/// Trait designed so RS-232 / USB-to-Serial weighbridge hardware can be
/// plugged in cleanly in a future version without modifying UI or DB layers.
pub trait ScaleProvider: Send + Sync {
    fn provider_name(&self) -> &'static str;
    fn read_weight(&self) -> ScaleReading;
}

pub struct ManualScaleProvider;

impl ScaleProvider for ManualScaleProvider {
    fn provider_name(&self) -> &'static str {
        "manual"
    }

    fn read_weight(&self) -> ScaleReading {
        ScaleReading {
            weight_kg: None,
            stable: true,
            source: "manual".to_string(),
        }
    }
}
