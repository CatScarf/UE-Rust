use crate::niagara_script_runtime_compiled_data::FNiagaraScriptRuntimeCompiledData;

/// Rapid-iteration parameter binding offset pair (`FNiagaraBoundParameter`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraCookedBoundParameter {
    pub parameter_name: String,
    pub size_in_bytes: usize,
    pub src_offset: usize,
    pub dest_offset: usize,
}

/// Cooked script parameter buffer & RI binding validator matching UE `FNiagaraScriptRuntimeCookedData`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraScriptRuntimeCookedDataImpl {
    pub cooked_compiled_data: FNiagaraScriptRuntimeCompiledData,
    pub cooked_execution_parameter_bytes: Vec<u8>,
    pub cooked_rapid_iteration_bindings: Vec<FNiagaraCookedBoundParameter>,
}

impl FNiagaraScriptRuntimeCookedDataImpl {
    /// Populate cooked execution buffer and rapid-iteration bindings (`Init`).
    pub fn init(
        &mut self,
        compiled_data: FNiagaraScriptRuntimeCompiledData,
        execution_parameter_bytes: Vec<u8>,
        bindings: Vec<FNiagaraCookedBoundParameter>,
    ) {
        self.cooked_compiled_data = compiled_data;
        self.cooked_execution_parameter_bytes = execution_parameter_bytes;
        self.cooked_rapid_iteration_bindings = bindings;
    }

    /// Validate all rapid-iteration bindings stay within source and destination buffers (`ValidateWithScript`).
    pub fn validate_with_script(&self, rapid_iteration_param_bytes: usize) -> bool {
        let exec_size = self.cooked_execution_parameter_bytes.len();
        for binding in &self.cooked_rapid_iteration_bindings {
            if binding.src_offset.saturating_add(binding.size_in_bytes)
                > rapid_iteration_param_bytes
                || binding.dest_offset.saturating_add(binding.size_in_bytes) > exec_size
            {
                return false;
            }
        }
        true
    }
}
