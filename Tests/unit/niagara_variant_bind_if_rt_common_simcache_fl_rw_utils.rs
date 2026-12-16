#[path = "niagara_simcache_gpu_baker_actor_cull_proxy.rs"]
mod niagara_simcache_gpu_baker_actor_cull_proxy;
use niagara::compiled_data::FNiagaraVariableBase;
use niagara::niagara_data_interface_render_target_common as rt_common;
use niagara::niagara_data_interface_render_target2d::ENiagaraRt2DFormat;
use niagara::niagara_data_interface_rw_utils as rw_utils;
use niagara::niagara_parameter_binding_interface as bind_if;
use niagara::niagara_sim_cache_function_library::UAsyncNiagaraCaptureSimCache;
use niagara::niagara_variant as nvar;

/// Execute unit tests for Variant, ParameterBindingInterface, RTCommon, SimCacheFunctionLibrary, and RWUtils.
pub fn run() -> Result<(), String> {
    test_niagara_variant()?;
    test_parameter_binding_interface()?;
    test_render_target_common()?;
    test_sim_cache_function_library()?;
    test_rw_attribute_helper()?;
    niagara_simcache_gpu_baker_actor_cull_proxy::run()?;
    Ok(())
}

/// Verify FNiagaraVariant validation, Position->Vector authored copy, and compile hashing.
fn test_niagara_variant() -> Result<(), String> {
    let mut pos_bytes = Vec::new();
    for v in [1.0f32, 2.0, 3.0] {
        pos_bytes.extend_from_slice(&v.to_le_bytes());
    }
    let pos_var = nvar::FNiagaraVariant::from_bytes(pos_bytes);
    let pos_type = nvar::FNiagaraVariantTypeSpec {
        type_name: "NiagaraPosition".to_string(),
        byte_size: 12,
        ..Default::default()
    };
    if !pos_var.is_valid(&pos_type) || pos_var.try_get_position() != Some([1.0, 2.0, 3.0]) {
        return Err("NiagaraVariant Position parse mismatch".to_string());
    }
    let authored = nvar::FNiagaraVariant::copy_for_authored_parameter(&pos_type, &pos_var);
    if authored.bytes.len() != 24
        || !authored.is_valid_parameter_value(&pos_type)
        || authored.try_get_position() != Some([1.0, 2.0, 3.0])
    {
        return Err("NiagaraVariant CopyForAuthoredParameter mismatch".to_string());
    }
    if authored.compute_compile_hash() == pos_var.compute_compile_hash() {
        return Err("NiagaraVariant compile hash should differ between 12B and 24B".to_string());
    }
    Ok(())
}

/// Verify FNiagaraParameterBindingInterfaceConstraints type/namespace checks and source mode.
fn test_parameter_binding_interface() -> Result<(), String> {
    let constraints = bind_if::FNiagaraParameterBindingInterfaceConstraints {
        flags: bind_if::FNiagaraBindingNamespaceFlags {
            allow_particle: true,
            allow_user: true,
            allow_static_variables: true,
            ..Default::default()
        },
        allowed_type_definitions: vec!["float".to_string()],
        allowed_data_interfaces: vec!["UNiagaraDataInterfaceSpline".to_string()],
        allowed_interfaces: vec!["ISplineProvider".to_string()],
        allowed_objects: vec!["UTexture".to_string()],
    };
    let p = FNiagaraVariableBase {
        name: "Particles.Speed".to_string(),
        type_name: "float".to_string(),
        ..Default::default()
    };
    let ty = bind_if::FNiagaraBindingTypeCheck {
        type_name: "Static:float".to_string(),
        is_static: true,
        ..Default::default()
    };
    if !constraints.is_supported_parameter(&p, &ty) {
        return Err("ParameterBindingInterface rejected valid static particle float".to_string());
    }
    if bind_if::get_binding_source_mode(
        bind_if::FBindingOwnerKind::SimulationStageParticleIterationState,
    ) != bind_if::ENiagaraBindingSourceDataMode::Particles
    {
        return Err("GetBindingSourceMode mismatch for sim stage iteration state".to_string());
    }
    Ok(())
}

/// Verify NiagaraDataInterfaceRenderTargetCommon typed-UAV format fallback chain and pixel format mapping.
fn test_render_target_common() -> Result<(), String> {
    let cfg = rt_common::FNiagaraRenderTargetCommonConfig::default();
    let resolved = cfg.get_render_target_format(true, ENiagaraRt2DFormat::RGBA8, |fmt| {
        fmt == ENiagaraRt2DFormat::RGBA32f
    });
    if resolved != Some(ENiagaraRt2DFormat::RGBA32f) {
        return Err(format!("RTCommon UAV remap chain mismatch: {resolved:?}"));
    }
    if rt_common::get_render_target_format_from_pixel_format("PF_FloatRGBA")
        != ENiagaraRt2DFormat::RGBA16f
    {
        return Err("RTCommon pixel format mapping mismatch".to_string());
    }
    Ok(())
}

/// Verify UAsyncNiagaraCaptureSimCache clamping, activation, and completion lifecycle.
fn test_sim_cache_function_library() -> Result<(), String> {
    let mut action =
        UAsyncNiagaraCaptureSimCache::capture_multi_frame(99, Some(10), 0, 0, true, 0.016);
    if action.capture_parameters.num_frames != 1 || action.capture_parameters.capture_rate != 1 {
        return Err("CaptureSimCacheMultiFrame did not clamp to >= 1".to_string());
    }
    action.activate();
    action.cancel(true);
    if action.is_running
        || !action.completed
        || !action.capture_succeeded
        || action.component_id.is_some()
    {
        return Err("AsyncNiagaraCaptureSimCache cancel/complete state mismatch".to_string());
    }
    Ok(())
}

/// Verify FNiagaraDataInterfaceRWAttributeHelper channel packing, swizzle strings, and type warnings.
fn test_rw_attribute_helper() -> Result<(), String> {
    let mut helper = rw_utils::FNiagaraDataInterfaceRWAttributeHelper::default();
    let warnings = helper.init(&[
        rw_utils::FRwGeneratedFunctionSpec {
            definition_name: "SetFloatValue".to_string(),
            attribute_name: Some("Density".to_string()),
            value_type_name: "float".to_string(),
            num_channels: 1,
        },
        rw_utils::FRwGeneratedFunctionSpec {
            definition_name: "SetVectorValue".to_string(),
            attribute_name: Some("Velocity".to_string()),
            value_type_name: "Vec3".to_string(),
            num_channels: 3,
        },
        rw_utils::FRwGeneratedFunctionSpec {
            definition_name: "SetVectorValue".to_string(),
            attribute_name: Some("Density".to_string()),
            value_type_name: "Vec3".to_string(),
            num_channels: 3,
        },
    ]);
    if warnings.len() != 1 || helper.total_channels != 4 || helper.get_grid_channel_string() != "4"
    {
        return Err("RWAttributeHelper init/warning mismatch".to_string());
    }
    let vel = helper
        .find_attribute_info("Velocity")
        .ok_or_else(|| "Missing Velocity attribute".to_string())?;
    let (num_str, swizzle) =
        rw_utils::FNiagaraDataInterfaceRWAttributeHelper::get_channel_strings(1, 3);
    if rw_utils::FNiagaraDataInterfaceRWAttributeHelper::get_attribute_index(vel, 2) != "3"
        || num_str != "3"
        || swizzle != "gba"
    {
        return Err("RWAttributeHelper swizzle/index mismatch".to_string());
    }
    Ok(())
}
