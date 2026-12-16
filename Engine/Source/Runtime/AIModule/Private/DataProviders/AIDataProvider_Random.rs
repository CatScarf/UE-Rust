use crate::data_providers_ai_data_provider::{EAIDataProviderValue, UAIDataProvider};

/// Data provider returning bounded pseudo-random float or integer values matching UE 6 UAIDataProvider_Random.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UAIDataProvider_Random {
    pub base: UAIDataProvider,
    pub min: f32,
    pub max: f32,
    pub integer: bool,
}

impl Default for UAIDataProvider_Random {
    /// Construct a `[0.0, 1.0]` continuous random data provider matching UE 6 defaults.
    fn default() -> Self {
        Self {
            base: UAIDataProvider::default(),
            min: 0.0,
            max: 1.0,
            integer: false,
        }
    }
}

impl UAIDataProvider_Random {
    /// Sample a value from uniform `[0, 1)` random draw `u`.
    pub fn sample(&self, u: f32) -> EAIDataProviderValue {
        let clamped = u.clamp(0.0, 0.999_999);
        let raw = self.min + (self.max - self.min) * clamped;
        if self.integer {
            EAIDataProviderValue::Int(raw.round() as i32)
        } else {
            EAIDataProviderValue::Float(raw)
        }
    }
}
