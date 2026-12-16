use std::sync::Arc;

use crate::niagara_script_runtime_compiled_data::{
    FNiagaraResolvedUObjectInfo, FNiagaraScriptRuntimeCompiledData,
};
use crate::niagara_script_runtime_transient_data::{
    FNiagaraBoundVmExternalFunction, FNiagaraScriptResolvedDataInterfaceInfo,
    FNiagaraScriptRuntimeTransientData,
};

/// Combined compiled + transient script runtime bundle matching UE `FNiagaraScriptRuntimeData`.
#[derive(Clone, Debug)]
pub struct FNiagaraScriptRuntimeData {
    pub compiled_data: Arc<FNiagaraScriptRuntimeCompiledData>,
    pub transient_data: Arc<FNiagaraScriptRuntimeTransientData>,
}

impl FNiagaraScriptRuntimeData {
    /// Construct runtime data pairing compiled handles and transient VM bindings.
    pub fn new(
        compiled_data: Arc<FNiagaraScriptRuntimeCompiledData>,
        transient_data: Arc<FNiagaraScriptRuntimeTransientData>,
    ) -> Self {
        Self {
            compiled_data,
            transient_data,
        }
    }

    /// Return resolved data interface slice matching `GetResolvedDataInterfaces`.
    pub fn get_resolved_data_interfaces(&self) -> &[FNiagaraScriptResolvedDataInterfaceInfo] {
        &self.compiled_data.resolved_data_interfaces
    }

    /// Return resolved UObject bindings matching `GetResolvedUObjects`.
    pub fn get_resolved_uobjects(&self) -> &[FNiagaraResolvedUObjectInfo] {
        &self.compiled_data.resolved_uobjects
    }

    /// Return bound VM external functions matching `GetCalledVMExternalFunctionBindings`.
    pub fn get_called_vm_external_function_bindings(&self) -> &[FNiagaraBoundVmExternalFunction] {
        &self.transient_data.called_vm_external_function_bindings
    }
}

/// GPU compute specialization alias matching `FNiagaraScriptComputeRuntimeData`.
pub type FNiagaraScriptComputeRuntimeData = FNiagaraScriptRuntimeData;

/// Particle event specialization alias matching `FNiagaraScriptEventRuntimeData`.
pub type FNiagaraScriptEventRuntimeData = FNiagaraScriptRuntimeData;
