use crate::data_providers_ai_data_provider::{EAIDataProviderValue, UAIDataProvider};
use std::collections::BTreeMap;

/// Data provider pulling named parameters from an active EQS query instance matching UE 6 UAIDataProvider_QueryParams.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UAIDataProvider_QueryParams {
    pub base: UAIDataProvider,
    pub param_name: String,
    pub float_value: f32,
    pub int_value: i32,
    pub bool_value: bool,
}

impl UAIDataProvider_QueryParams {
    /// Bind `param_name` against a table of named EQS query parameters.
    pub fn bind_from_params(
        &mut self,
        named_params: &BTreeMap<String, f32>,
    ) -> EAIDataProviderValue {
        if let Some(&v) = named_params.get(&self.param_name) {
            self.float_value = v;
            self.int_value = v as i32;
            self.bool_value = v != 0.0;
        }
        EAIDataProviderValue::Float(self.float_value)
    }
}
