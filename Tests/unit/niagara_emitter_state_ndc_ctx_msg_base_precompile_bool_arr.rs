#[path = "niagara_array_id_ndc_common_editor_base_di_bind_runtime_data.rs"]
mod niagara_array_id_ndc_common_editor_base_di_bind_runtime_data;
use niagara::niagara_data_channel_access_context::{
    FNDCAccessContext, FNDCSpawnedSystemRef, FNiagaraDataChannelSearchParameters,
};
use niagara::niagara_data_interface_array_int_impl::{
    BOOL_GPU_ARRAY_ELEMENT_SIZE_BYTES, pack_bool_gpu_array, verify_bool_gpu_array_layout,
};
use niagara::niagara_message_data_base::UNiagaraMessageDataBase;
use niagara::niagara_precompile_container::UNiagaraPrecompileContainer;
use niagara::niagara_system_emitter_state::{
    FEmitterStateLoopDelayRange, FNiagaraEmitterStateData,
    NIAGARA_CV_EMITTER_STATE_ADD_LOOP_DELAY_ENABLED,
};

/// Execute unit tests for Batch 68 emitter state, NDC access context, message data base, precompile container, and bool GPU layout.
pub fn run() -> Result<(), String> {
    test_system_emitter_state()?;
    test_ndc_access_context()?;
    test_message_data_base()?;
    test_precompile_container_and_bool_array()?;
    niagara_array_id_ndc_common_editor_base_di_bind_runtime_data::run()?;
    Ok(())
}

/// Verify FNiagaraEmitterStateData::PostSerialize legacy LoopDelay upgrade logic.
fn test_system_emitter_state() -> Result<(), String> {
    let mut state = FNiagaraEmitterStateData {
        loop_delay: FEmitterStateLoopDelayRange {
            min: 0.5,
            max: 1.0,
            parameter_offset: -1,
        },
        loop_delay_enabled: false,
    };
    state.post_serialize(true, NIAGARA_CV_EMITTER_STATE_ADD_LOOP_DELAY_ENABLED - 1);
    if !state.loop_delay_enabled {
        return Err("Legacy non-zero loop delay should enable loop_delay_enabled".to_string());
    }
    let mut modern = FNiagaraEmitterStateData {
        loop_delay: FEmitterStateLoopDelayRange {
            min: 0.5,
            max: 1.0,
            parameter_offset: -1,
        },
        loop_delay_enabled: false,
    };
    modern.post_serialize(true, NIAGARA_CV_EMITTER_STATE_ADD_LOOP_DELAY_ENABLED);
    if modern.loop_delay_enabled {
        return Err(
            "Modern custom version should preserve explicit loop_delay_enabled=false".to_string(),
        );
    }
    Ok(())
}

/// Verify FNDCAccessContext and FNiagaraDataChannelSearchParameters location override resolution.
fn test_ndc_access_context() -> Result<(), String> {
    let spawned = FNDCSpawnedSystemRef::new(Some(42));
    if spawned.spawned_system_id != Some(42) {
        return Err("FNDCSpawnedSystemRef mismatch".to_string());
    }
    let ctx = FNDCAccessContext {
        owning_component_location: Some([1.0, 2.0, 3.0]),
        location: [9.0, 9.0, 9.0],
        override_location: false,
    };
    let overridden = FNiagaraDataChannelSearchParameters {
        owning_component_location: Some([1.0, 2.0, 3.0]),
        location: [9.0, 9.0, 9.0],
        override_location: true,
    };
    if ctx.get_location() != [1.0, 2.0, 3.0] || overridden.get_location() != [9.0, 9.0, 9.0] {
        return Err("NDC access context GetLocation mismatch".to_string());
    }
    Ok(())
}

/// Verify UNiagaraMessageDataBase class and deep property equality.
fn test_message_data_base() -> Result<(), String> {
    let mut a = UNiagaraMessageDataBase {
        class_name: "Warning".to_string(),
        ..Default::default()
    };
    a.properties.insert("Code".to_string(), "W01".to_string());
    let mut b = a.clone();
    if !a.equals(&b) {
        return Err("Identical UNiagaraMessageDataBase should compare equal".to_string());
    }
    b.class_name = "Error".to_string();
    if a.equals(&b) {
        return Err("Different message class names must compare unequal".to_string());
    }
    Ok(())
}

/// Verify UNiagaraPrecompileContainer and 1-byte bool GPU array invariant.
fn test_precompile_container_and_bool_array() -> Result<(), String> {
    let mut container = UNiagaraPrecompileContainer::new(Some("NS_Test".to_string()));
    container.add_script("SpawnScript");
    if container.scripts != vec!["SpawnScript".to_string()]
        || !verify_bool_gpu_array_layout()
        || BOOL_GPU_ARRAY_ELEMENT_SIZE_BYTES != 1
        || pack_bool_gpu_array(&[false, true, false]) != vec![0u8, 1u8, 0u8]
    {
        return Err("PrecompileContainer or bool GPU layout mismatch".to_string());
    }
    Ok(())
}
