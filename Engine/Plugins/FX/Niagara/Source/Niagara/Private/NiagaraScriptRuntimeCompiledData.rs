use crate::compiled_data::FNiagaraVariableBase;
use crate::niagara_script_runtime_transient_data::FNiagaraScriptResolvedDataInterfaceInfo;

/// Compiled UObject binding metadata stored on script VM executable data.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraScriptUObjectCompileInfo {
    pub variable: FNiagaraVariableBase,
}

/// Resolved UObject binding stored inside `FNiagaraScriptRuntimeCompiledData`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraResolvedUObjectInfo {
    pub resolved_variable: FNiagaraVariableBase,
    pub object_path: Option<String>,
}

/// Compiled data interface descriptor from `FNiagaraVMExecutableData`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraScriptDataInterfaceCompileInfo {
    pub name: String,
    pub type_name: String,
}

/// Minimal compiled VM snapshot checked by `FNiagaraScriptRuntimeCompiledData::ValidateWithScript`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraScriptVmValidationView {
    pub script_path: String,
    pub data_interface_info: Vec<FNiagaraScriptDataInterfaceCompileInfo>,
    pub uobject_infos: Vec<FNiagaraScriptUObjectCompileInfo>,
}

/// Runtime compiled binding payload matching UE `FNiagaraScriptRuntimeCompiledData`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraScriptRuntimeCompiledData {
    pub resolved_data_interfaces: Vec<FNiagaraScriptResolvedDataInterfaceInfo>,
    pub resolved_uobjects: Vec<FNiagaraResolvedUObjectInfo>,
}

impl FNiagaraScriptRuntimeCompiledData {
    /// Validate compiled DI and UObject counts against `script` (`ValidateWithScript`).
    /// Note: UObjects may be written to more than one parameter, so `resolved_uobjects.len() >= uobject_infos.len()` is valid.
    pub fn validate_with_script(
        &self,
        script: &FNiagaraScriptVmValidationView,
    ) -> Result<(), String> {
        if script.data_interface_info.len() != self.resolved_data_interfaces.len() {
            return Err(format!(
                "Data interface count mismatch during presave for {}: compiled={} resolved={}",
                script.script_path,
                script.data_interface_info.len(),
                self.resolved_data_interfaces.len()
            ));
        }
        if script.uobject_infos.len() > self.resolved_uobjects.len() {
            return Err(format!(
                "UObject count mismatch during presave for {}: compiled={} resolved={}",
                script.script_path,
                script.uobject_infos.len(),
                self.resolved_uobjects.len()
            ));
        }
        Ok(())
    }
}
