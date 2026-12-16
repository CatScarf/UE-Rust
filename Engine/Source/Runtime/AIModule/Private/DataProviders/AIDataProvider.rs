/// Typed value bound to an AI data provider matching UE 6 FAIDataProviderValue.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EAIDataProviderValue {
    Float(f32),
    Int(i32),
    Bool(bool),
}

impl Default for EAIDataProviderValue {
    /// Default provider value is `Float(0.0)`.
    fn default() -> Self {
        Self::Float(0.0)
    }
}

/// Bindable scalar parameter supporting static defaults or dynamic provider resolution matching UE 6 FAIDataProviderTypedValue.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FAIDataProviderFloatValue {
    pub default_value: f32,
    pub data_field: String,
    pub resolved_value: Option<f32>,
}

impl FAIDataProviderFloatValue {
    /// Return the dynamically resolved value if bound, otherwise `default_value`.
    pub fn get_value(&self) -> f32 {
        self.resolved_value.unwrap_or(self.default_value)
    }
}

/// Base class for dynamic AI parameter providers matching UE 6 UAIDataProvider.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UAIDataProvider {
    pub provider_name: String,
}

impl UAIDataProvider {
    /// Resolve a float value for `field_name`, returning `None` when unbound.
    pub fn bind_data(&self, _field_name: &str) -> Option<EAIDataProviderValue> {
        None
    }
}
