use std::sync::Arc;

use niagara::niagara_data_channel_common_impl::FNiagaraDataChannelUpdateContext;
use niagara::niagara_data_interface_array_niagara_id_impl::{
    FNiagaraArrayIdElement, UNiagaraDataInterfaceArrayNiagaraIdImpl,
};
use niagara::niagara_data_interface_binding_instance::FNiagaraDataInterfaceBindingInstance;
use niagara::niagara_editor_data_base::{FNiagaraGraphViewSettings, UNiagaraEditorDataBase};
use niagara::niagara_script_runtime_compiled_data::FNiagaraScriptRuntimeCompiledData;
use niagara::niagara_script_runtime_data::FNiagaraScriptRuntimeData;
use niagara::niagara_script_runtime_transient_data::{
    FNiagaraScriptExternalFunctionBindingInfo, FNiagaraScriptResolvedDataInterfaceInfo,
    FNiagaraScriptRuntimeTransientData,
};

/// Execute unit tests for Batch 69 completing 100% UE 6 Niagara runtime coverage.
pub fn run() -> Result<(), String> {
    test_array_niagara_id()?;
    test_ndc_update_context()?;
    test_editor_data_base_and_binding_instance()?;
    test_script_runtime_data()?;
    Ok(())
}

/// Verify UNiagaraDataInterfaceArrayNiagaraID clamped indexing and resize.
fn test_array_niagara_id() -> Result<(), String> {
    let mut arr = UNiagaraDataInterfaceArrayNiagaraIdImpl::default();
    arr.resize(2);
    arr.int_data[0] = FNiagaraArrayIdElement {
        index: 5,
        acquire_tag: 1,
    };
    arr.int_data[1] = FNiagaraArrayIdElement {
        index: 8,
        acquire_tag: 2,
    };
    if arr.length() != 2 || arr.get_clamped(99).index != 8 || arr.get_clamped(-5).index != 5 {
        return Err("ArrayNiagaraID clamped access mismatch".to_string());
    }
    Ok(())
}

/// Verify FNiagaraDataChannelUpdateContext range construction.
fn test_ndc_update_context() -> Result<(), String> {
    let ctx = FNiagaraDataChannelUpdateContext::from_range(Some(7), 10, 4);
    if ctx.first_new_data_index != 10 || ctx.last_new_data_index != 13 || ctx.new_element_count != 4
    {
        return Err("NDC update context range mismatch".to_string());
    }
    Ok(())
}

/// Verify FNiagaraGraphViewSettings, UNiagaraEditorDataBase, and FNiagaraDataInterfaceBindingInstance.
fn test_editor_data_base_and_binding_instance() -> Result<(), String> {
    let invalid = FNiagaraGraphViewSettings::default();
    let valid = FNiagaraGraphViewSettings::new([12.0, -4.0], 1.5);
    if invalid.is_valid()
        || !valid.is_valid()
        || valid.get_location() != [12.0, -4.0]
        || (valid.get_zoom() - 1.5).abs() > 1e-6
    {
        return Err("GraphViewSettings mismatch".to_string());
    }
    let mut editor_data = UNiagaraEditorDataBase::default();
    editor_data.post_load_from_owner(Some(101));
    editor_data.broadcast_persistent_data_changed();
    let bind = FNiagaraDataInterfaceBindingInstance::new("Update", "CurveDI", 0);
    if editor_data.owner_id != Some(101)
        || editor_data.persistent_change_count != 1
        || !bind.is_valid()
    {
        return Err("EditorDataBase or BindingInstance mismatch".to_string());
    }
    Ok(())
}

/// Verify FNiagaraScriptRuntimeData delegates compiled and transient slices cleanly.
fn test_script_runtime_data() -> Result<(), String> {
    let resolved = vec![FNiagaraScriptResolvedDataInterfaceInfo {
        name: "Curve".to_string(),
        compile_name: "Curve_0".to_string(),
        resolved_source_path: "/Game/Curve".to_string(),
        user_ptr_idx: -1,
    }];
    let funcs = vec![FNiagaraScriptExternalFunctionBindingInfo {
        name: "Eval".to_string(),
        owner_name: "Curve_0".to_string(),
        num_outputs: 1,
    }];
    let compiled = Arc::new(FNiagaraScriptRuntimeCompiledData {
        resolved_data_interfaces: resolved.clone(),
        resolved_uobjects: Vec::new(),
    });
    let transient = Arc::new(FNiagaraScriptRuntimeTransientData::new_cooked(
        vec![Some("DICurve".to_string())],
        &resolved,
        &funcs,
    ));
    let runtime = FNiagaraScriptRuntimeData::new(compiled, transient);
    if runtime.get_resolved_data_interfaces().len() != 1
        || !runtime.get_resolved_uobjects().is_empty()
        || runtime.get_called_vm_external_function_bindings().len() != 1
    {
        return Err("ScriptRuntimeData delegation mismatch".to_string());
    }
    Ok(())
}
