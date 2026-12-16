/// Binding from a rapid-iteration parameter into a cooked execution store.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraBoundParameter {
    pub parameter_size: i32,
    pub src_offset: i32,
    pub dest_offset: i32,
}

/// Cooked script data validated against a script instance.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraScriptRuntimeCookedData {
    pub cooked_script_runtime_compiled_data: Vec<u8>,
    pub cooked_execution_parameter_store: Vec<u8>,
    pub cooked_rapid_iteration_bindings: Vec<FNiagaraBoundParameter>,
}

impl FNiagaraScriptRuntimeCookedData {
    /// Validate every rapid-iteration binding against both parameter data arrays.
    pub fn validate_with_script(&self, rapid_iteration_parameter_data_size: i32) -> bool {
        let script_execution_parameter_size = self.cooked_execution_parameter_store.len() as i32;
        for binding in &self.cooked_rapid_iteration_bindings {
            let parameter_size = binding.parameter_size;
            if binding.src_offset + parameter_size > rapid_iteration_parameter_data_size
                || binding.dest_offset + parameter_size > script_execution_parameter_size
            {
                return false;
            }
        }
        true
    }
}
