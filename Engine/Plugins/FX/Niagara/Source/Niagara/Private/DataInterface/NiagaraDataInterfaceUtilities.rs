use crate::compiled_data::{ENiagaraSimTarget, FNiagaraVariableBase};

/// Usage context yielded when iterating data interfaces matching `FNiagaraDataInterfaceUtilities::FDataInterfaceUsageContext`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FDataInterfaceUsageContext {
    pub owner_object_name: String,
    pub variable: FNiagaraVariableBase,
    pub data_interface_id: u64,
}

/// Parameter store entry representing a data interface binding.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraParamStoreDIEntry {
    pub variable: FNiagaraVariableBase,
    pub data_interface_id: Option<u64>,
}

/// Minimal parameter store snapshot inspected by `FNiagaraDataInterfaceUtilities`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraDIParameterStoreView {
    pub entries: Vec<FNiagaraParamStoreDIEntry>,
}

impl FNiagaraDIParameterStoreView {
    /// Locate the variable associated with `di_id` matching `FindVariableFromDataInterface`.
    pub fn find_variable_from_data_interface(&self, di_id: u64) -> Option<&FNiagaraVariableBase> {
        self.entries
            .iter()
            .find(|e| e.data_interface_id == Some(di_id))
            .map(|e| &e.variable)
    }
}

/// Resolved data interface binding matching `FNiagaraScriptResolvedDataInterfaceInfo`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraResolvedDIInfo {
    pub compile_name: String,
    pub resolved_variable: FNiagaraVariableBase,
    pub resolved_data_interface_id: Option<u64>,
}

/// External VM function binding matching `FVMExternalFunctionBindingInfo`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraVMExternalFuncBinding {
    pub name: String,
    pub owner_name: String,
}

/// GPU generated function metadata matching `FNiagaraDataInterfaceGeneratedFunction`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraDIGeneratedFunction {
    pub definition_name: String,
    pub instance_name: String,
}

/// GPU parameter info for one DI slot matching `FNiagaraDataInterfaceGPUParamInfo`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraDIGPUParamInfo {
    pub data_interface_hlsl_symbol: String,
    pub generated_functions: Vec<FNiagaraDIGeneratedFunction>,
}

/// Script snapshot inspected by `ForEachVMFunction`, `ForEachGpuFunction`, and `ForEachDataInterface`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraUtilityScriptView {
    pub script_name: String,
    pub owner_name: String,
    pub vm_executable_valid: bool,
    pub called_vm_functions: Vec<FNiagaraVMExternalFuncBinding>,
    pub resolved_data_interfaces: Vec<FNiagaraResolvedDIInfo>,
    pub gpu_param_infos: Vec<FNiagaraDIGPUParamInfo>,
    pub execution_ready_store: FNiagaraDIParameterStoreView,
}

/// Emitter instance view inspected by `ForEachDataInterface(SystemInstance)`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraUtilityEmitterInstanceView {
    pub emitter_name: String,
    pub is_stateful: bool,
    pub is_disabled: bool,
    pub sim_target: ENiagaraSimTarget,
    pub spawn_params: FNiagaraDIParameterStoreView,
    pub update_params: FNiagaraDIParameterStoreView,
    pub event_params: Vec<FNiagaraDIParameterStoreView>,
    pub gpu_combined_params: Option<FNiagaraDIParameterStoreView>,
}

/// System instance view inspected by `ForEachDataInterface(SystemInstance)`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraUtilitySystemInstanceView {
    pub system_name: String,
    pub simulation_valid: bool,
    pub override_params: Option<FNiagaraDIParameterStoreView>,
    pub system_spawn_params: FNiagaraDIParameterStoreView,
    pub system_update_params: FNiagaraDIParameterStoreView,
    pub emitters: Vec<FNiagaraUtilityEmitterInstanceView>,
}

/// Traverse every VM external function binding matching `runtime_resolved_di_id` (`ForEachVMFunctionImpl`).
pub fn for_each_vm_function<F>(
    runtime_resolved_di_id: u64,
    scripts: &[FNiagaraUtilityScriptView],
    parameter_store: &FNiagaraDIParameterStoreView,
    mut action: F,
) where
    F: FnMut(&str, &FNiagaraVMExternalFuncBinding) -> bool,
{
    if runtime_resolved_di_id == 0 {
        return;
    }
    let override_user_var =
        parameter_store.find_variable_from_data_interface(runtime_resolved_di_id);

    for script in scripts {
        if !script.vm_executable_valid {
            continue;
        }
        for binding in &script.called_vm_functions {
            for resolved_di in &script.resolved_data_interfaces {
                if resolved_di.compile_name != binding.owner_name {
                    continue;
                }
                let matches_direct =
                    resolved_di.resolved_data_interface_id == Some(runtime_resolved_di_id);
                let matches_user =
                    override_user_var.is_some_and(|v| v == &resolved_di.resolved_variable);
                if (matches_direct || matches_user) && !action(&script.script_name, binding) {
                    return;
                }
            }
        }
    }
}

/// Traverse every GPU generated function matching `runtime_resolved_di_id` (`ForEachGpuFunctionImpl`).
pub fn for_each_gpu_function<F>(
    runtime_resolved_di_id: u64,
    scripts: &[FNiagaraUtilityScriptView],
    parameter_store: &FNiagaraDIParameterStoreView,
    mut action: F,
) where
    F: FnMut(&str, &FNiagaraDIGeneratedFunction) -> bool,
{
    if runtime_resolved_di_id == 0 {
        return;
    }
    let override_user_var =
        parameter_store.find_variable_from_data_interface(runtime_resolved_di_id);

    for script in scripts {
        let count = script
            .resolved_data_interfaces
            .len()
            .min(script.gpu_param_infos.len());
        for i in 0..count {
            let resolved_di = &script.resolved_data_interfaces[i];
            if resolved_di.resolved_data_interface_id.is_none() {
                continue;
            }
            let matches_direct =
                resolved_di.resolved_data_interface_id == Some(runtime_resolved_di_id);
            let matches_user =
                override_user_var.is_some_and(|v| v == &resolved_di.resolved_variable);
            if matches_direct || matches_user {
                for gen_fn in &script.gpu_param_infos[i].generated_functions {
                    if !action(&script.script_name, gen_fn) {
                        return;
                    }
                }
            }
        }
    }
}

/// Visit every bound data interface in a parameter store matching `ForEachDataInterface(ParameterStore)`.
pub fn for_each_data_interface_in_store<F>(
    owner_object_name: &str,
    store: &FNiagaraDIParameterStoreView,
    action: &mut F,
) where
    F: FnMut(&FDataInterfaceUsageContext) -> bool,
{
    for entry in &store.entries {
        if let Some(di_id) = entry.data_interface_id {
            let ctx = FDataInterfaceUsageContext {
                owner_object_name: owner_object_name.to_string(),
                variable: entry.variable.clone(),
                data_interface_id: di_id,
            };
            let _ = action(&ctx);
        }
    }
}

/// Visit all data interfaces across a system instance matching `ForEachDataInterface(SystemInstance)`.
pub fn for_each_data_interface_in_system_instance<F>(
    system_instance: &FNiagaraUtilitySystemInstanceView,
    mut action: F,
) where
    F: FnMut(&FDataInterfaceUsageContext) -> bool,
{
    if !system_instance.simulation_valid {
        return;
    }
    if let Some(overrides) = &system_instance.override_params {
        for_each_data_interface_in_store(&system_instance.system_name, overrides, &mut action);
    }
    for_each_data_interface_in_store(
        &system_instance.system_name,
        &system_instance.system_spawn_params,
        &mut action,
    );
    for_each_data_interface_in_store(
        &system_instance.system_name,
        &system_instance.system_update_params,
        &mut action,
    );

    for emitter in &system_instance.emitters {
        if !emitter.is_stateful || emitter.is_disabled {
            continue;
        }
        for_each_data_interface_in_store(&emitter.emitter_name, &emitter.spawn_params, &mut action);
        for_each_data_interface_in_store(
            &emitter.emitter_name,
            &emitter.update_params,
            &mut action,
        );
        for event_store in &emitter.event_params {
            for_each_data_interface_in_store(&emitter.emitter_name, event_store, &mut action);
        }
        if emitter.sim_target == ENiagaraSimTarget::GPUComputeSim
            && let Some(gpu_store) = &emitter.gpu_combined_params
        {
            for_each_data_interface_in_store(&emitter.emitter_name, gpu_store, &mut action);
        }
    }
}

/// Visit all data interfaces across system scripts matching `ForEachDataInterface(UNiagaraSystem)`.
pub fn for_each_data_interface_in_system<F>(scripts: &[FNiagaraUtilityScriptView], mut action: F)
where
    F: FnMut(&FDataInterfaceUsageContext) -> bool,
{
    for script in scripts {
        for_each_data_interface_in_store(
            &script.owner_name,
            &script.execution_ready_store,
            &mut action,
        );
    }
}
