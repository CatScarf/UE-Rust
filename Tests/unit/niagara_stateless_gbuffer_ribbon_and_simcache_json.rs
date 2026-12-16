#[path = "niagara_skel_conn_template_rt_cache_burst_debug.rs"]
mod niagara_skel_conn_template_rt_cache_burst_debug;
use niagara::compiled_data::FNiagaraVariableBase;
use niagara::data_set_accessor::store_half;
use niagara::niagara_data_interface::FNiagaraDISetShaderParametersContext;
use niagara::niagara_data_interface_gbuffer as gbuffer;
use niagara::niagara_data_interface_ribbon as ndi_ribbon;
use niagara::niagara_sim_cache_json as sc_json;
use niagara::niagara_stateless_common as sl_common;
use niagara::niagara_stateless_emitter_data_build_context as sl_build;
use niagara::ribbons::FNiagaraRibbonShapePoint;
use ue_core::transform::{FQuat, FTransform};

/// Execute unit tests for stateless common, build context, GBuffer DI, Ribbon DI, and SimCacheJson.
pub fn run() -> Result<(), String> {
    test_stateless_common()?;
    test_stateless_build_context()?;
    test_gbuffer_di()?;
    test_ribbon_di()?;
    test_sim_cache_json()?;
    niagara_skel_conn_template_rt_cache_burst_debug::run()?;
    Ok(())
}

/// Verify 3x3 stateless space transform remap table, feature mask updates, and Particles prefix stripping.
fn test_stateless_common() -> Result<(), String> {
    let l2w = FTransform {
        rotation: FQuat([0.0, 0.0, 0.0, 1.0]),
        translation: [10.0, 20.0, 30.0],
        scale: [2.0, 2.0, 2.0],
    };
    let mut local_spaces = sl_common::FNiagaraStatelessSpaceTransforms::default();
    local_spaces.initialize_transforms(true, l2w);
    let sim_to_world = local_spaces.transform_position(
        sl_common::ENiagaraCoordinateSpace::Simulation,
        sl_common::ENiagaraCoordinateSpace::World,
        [1.0, 2.0, 3.0],
    );
    if (sim_to_world[0] - 12.0).abs() > 1e-4
        || (sim_to_world[1] - 24.0).abs() > 1e-4
        || (sim_to_world[2] - 36.0).abs() > 1e-4
    {
        return Err(format!("Local->World transform mismatch: {sim_to_world:?}"));
    }
    let roundtrip = local_spaces.transform_position(
        sl_common::ENiagaraCoordinateSpace::World,
        sl_common::ENiagaraCoordinateSpace::Simulation,
        sim_to_world,
    );
    if (roundtrip[0] - 1.0).abs() > 1e-4 || (roundtrip[2] - 3.0).abs() > 1e-4 {
        return Err(format!("World->Local inverse mismatch: {roundtrip:?}"));
    }
    if local_spaces.update_transforms(l2w) {
        return Err("Unchanged transform should return false".to_string());
    }

    let mut globals = sl_common::FNiagaraStatelessGlobals::default();
    if globals.current_variables.len() != 19 || globals.previous_variables.len() != 10 {
        return Err("Canonical stateless variable count mismatch".to_string());
    }
    globals.set_update_feature_mask(sl_common::STATELESS_FEATURE_EXECUTE_GPU, false);
    if !globals.update_settings()
        || globals.feature_mask != sl_common::STATELESS_FEATURE_EXECUTE_CPU
    {
        return Err("Stateless feature mask toggle failed".to_string());
    }

    let pvar = FNiagaraVariableBase {
        name: "Particles.Velocity".to_string(),
        type_name: "Vec3".to_string(),
        ..Default::default()
    };
    let converted = sl_common::convert_particle_variable_to_stateless(&pvar);
    if converted.name != "Velocity" {
        return Err(format!("Expected 'Velocity', got '{}'", converted.name));
    }
    Ok(())
}

/// Verify static buffer 4-byte dedup, 16-byte min safe padding, shared built data uniqueness, and promotion.
fn test_stateless_build_context() -> Result<(), String> {
    let pos_var = FNiagaraVariableBase {
        name: "Position".to_string(),
        type_name: "Position".to_string(),
        ..Default::default()
    };
    let mut ctx = sl_build::FNiagaraStatelessEmitterDataBuildContext::new(vec![pos_var.clone()]);
    if ctx.find_particle_variable_index(&pos_var) != 0 {
        return Err("Expected particle variable index 0".to_string());
    }

    let i0 = ctx.add_static_data_f32(&[1.0, 2.0])?;
    let i1 = ctx.add_static_data_f32(&[2.0])?;
    if i0 != 0 || i1 != 1 {
        return Err(format!("Static buffer dedup mismatch: i0={i0} i1={i1}"));
    }
    if ctx.add_static_data_bytes(&[1, 2, 3]).is_ok() {
        return Err("Non-4-byte static data should fail".to_string());
    }

    ctx.pre_module_build(16);
    let b0 = ctx.allocate_built_data(5, 4);
    let b1 = ctx.allocate_built_data(8, 8);
    if b0 != 0 || b1 != 8 {
        return Err(format!("Built data alignment mismatch: b0={b0} b1={b1}"));
    }
    ctx.add_particle_simulation_exec_simulate(42);

    let s0 = ctx.allocate_shared_built_data("SharedNoise", 12, 16)?;
    if s0 != 0 || ctx.allocate_shared_built_data("SharedNoise", 4, 4).is_ok() {
        return Err("Duplicate shared built data should fail".to_string());
    }

    let scalar = FNiagaraVariableBase {
        name: "User.Scale".to_string(),
        type_name: "Float".to_string(),
        ..Default::default()
    };
    let word_off =
        ctx.add_renderer_binding_or_promote(&scalar, sl_build::EStatelessPromoteTarget::Vec3);
    if word_off != 0 || ctx.emitter_data.expressions.len() != 1 {
        return Err("Float-to-Vec3 binding promotion failed".to_string());
    }

    let built = ctx.finalize();
    if built.static_data_buffer_cpu.len() != sl_build::STATELESS_MIN_SAFE_BUFFER_SIZE
        || !built.render_resources_initialized
        || built.simulate_functions.len() != 1
    {
        return Err("Finalize padding or simulation list mismatch".to_string());
    }
    Ok(())
}

/// Verify GBuffer DI 14 attribute signatures, PartialDepth misc flag, version upgrade, and black fallback.
fn test_gbuffer_di() -> Result<(), String> {
    let fns = gbuffer::UNiagaraDataInterfaceGBuffer::get_functions_internal();
    if fns.len() != 14 {
        return Err(format!("Expected 14 GBuffer functions, got {}", fns.len()));
    }
    let partial = fns
        .iter()
        .find(|f| f.sig.name == "DecodePartialDepth")
        .ok_or_else(|| "Missing DecodePartialDepth".to_string())?;
    if partial.misc_usage_bitmask != gbuffer::MISC_USAGE_USES_PARTIAL_DEPTH_COLLISION_QUERY {
        return Err("PartialDepth misc usage flag mismatch".to_string());
    }
    if !gbuffer::UNiagaraDataInterfaceGBuffer::get_function_hlsl("DecodeShadingModelID")
        || gbuffer::UNiagaraDataInterfaceGBuffer::get_function_hlsl("UnknownFn")
    {
        return Err("GetFunctionHLSL lookup mismatch".to_string());
    }

    let mut old_sig = fns[0].clone();
    old_sig.function_version = gbuffer::GBUFFER_VERSION_INITIAL;
    old_sig.sig.input_types.pop();
    if !gbuffer::UNiagaraDataInterfaceGBuffer::upgrade_function_call(&mut old_sig)
        || old_sig.apply_viewport_offset_default != Some(false)
        || old_sig.function_version != gbuffer::GBUFFER_VERSION_LATEST
    {
        return Err("GBuffer version upgrade mismatch".to_string());
    }

    let ctx = FNiagaraDISetShaderParametersContext {
        resource_offsets: vec![8],
        ..Default::default()
    };
    let fallback = gbuffer::UNiagaraDataInterfaceGBuffer::set_shader_parameters(
        &ctx,
        8,
        Some((99, false)),
        777,
    );
    let produced = gbuffer::UNiagaraDataInterfaceGBuffer::set_shader_parameters(
        &ctx,
        8,
        Some((99, true)),
        777,
    );
    if !fallback.used_black_fallback
        || fallback.velocity_texture_id != Some(777)
        || produced.used_black_fallback
        || produced.velocity_texture_id != Some(99)
    {
        return Err("GBuffer velocity texture produced/fallback mismatch".to_string());
    }
    Ok(())
}

/// Verify Ribbon DI auto-normals, arc-length V normalization, variadic validation, and versioned polling.
fn test_ribbon_di() -> Result<(), String> {
    if !ndi_ribbon::UNiagaraDataInterfaceRibbon::validate_variadic_binding(
        ndi_ribbon::SET_RIBBON_SHAPE_NAME,
        &["Vec2", "Vec2"],
    ) || ndi_ribbon::UNiagaraDataInterfaceRibbon::validate_variadic_binding(
        ndi_ribbon::SET_RIBBON_SHAPE_NAME,
        &["Vec2", "Float"],
    ) {
        return Err("Ribbon DI variadic binding validation mismatch".to_string());
    }

    let mut di = ndi_ribbon::UNiagaraDataInterfaceRibbon {
        ribbon_shape_closed: false,
        ..Default::default()
    };
    di.init_per_instance_data(1);
    di.vm_set_ribbon_shape(1, true, &[[0.0, 0.0], [1.0, 0.0], [3.0, 0.0]]);
    let mut ver = 0u32;
    let shape = di
        .get_ribbon_shape(1, &mut ver)
        .ok_or_else(|| "Expected valid ribbon shape".to_string())?;
    if ver != 1
        || (shape.points[0].texture_v - 0.0).abs() > 1e-4
        || (shape.points[1].texture_v - (1.0 / 3.0)).abs() > 1e-4
        || (shape.points[2].texture_v - 1.0).abs() > 1e-4
        || (shape.points[1].normal[1] - 1.0).abs() > 1e-4
    {
        return Err(format!("Ribbon auto-normals/V mismatch: {shape:?}"));
    }
    if di.get_ribbon_shape(1, &mut ver).is_some() {
        return Err("Unchanged version must return None".to_string());
    }

    di.vm_set_ribbon_shape_full(
        1,
        true,
        &[
            FNiagaraRibbonShapePoint {
                position: [0.0, 0.0],
                normal: [0.0, -1.0],
                texture_v: 0.0,
            },
            FNiagaraRibbonShapePoint {
                position: [0.0, 2.0],
                normal: [1.0, 0.0],
                texture_v: 1.0,
            },
        ],
    );
    if di.get_ribbon_shape(1, &mut ver).is_none() || ver != 2 {
        return Err("VMSetRibbonShapeFull did not bump version".to_string());
    }
    di.destroy_per_instance_data(1);
    Ok(())
}

/// Verify SimCacheJson single-file export, attribute lexical sorting, grouped Vec2/half arrays, and folder export.
fn test_sim_cache_json() -> Result<(), String> {
    let cache = sc_json::FSimCacheJsonInput {
        valid: true,
        cache_name: "My:Cache".to_string(),
        system_asset: "/Game/FX/NS_Test".to_string(),
        cache_guid: "01234567".to_string(),
        start_seconds: 0.0,
        duration_seconds: 1.5,
        num_frames: 1,
        system_frames: vec![sc_json::FSimCacheJsonFrame {
            num_instances: 1,
            attributes: vec![
                sc_json::FSimCacheJsonAttribute {
                    name: "ZAttr".to_string(),
                    type_name: "Int".to_string(),
                    type_size_bytes: 4,
                    ints: vec![7],
                    ..Default::default()
                },
                sc_json::FSimCacheJsonAttribute {
                    name: "AAttr".to_string(),
                    type_name: "Vec2".to_string(),
                    type_size_bytes: 8,
                    floats: vec![1.0, 2.0],
                    halfs: vec![store_half(0.5), store_half(1.5)],
                    ..Default::default()
                },
            ],
        }],
        emitters: vec![sc_json::FSimCacheJsonEmitter {
            name: "Emitter/A".to_string(),
            frames: vec![sc_json::FSimCacheJsonFrame::default()],
        }],
    };

    let json = sc_json::FNiagaraSimCacheJson::to_json(&cache)
        .ok_or_else(|| "Valid cache should produce JSON".to_string())?;
    let a_pos = json
        .find("\"Name\":\"AAttr\"")
        .ok_or_else(|| "Missing AAttr".to_string())?;
    let z_pos = json
        .find("\"Name\":\"ZAttr\"")
        .ok_or_else(|| "Missing ZAttr".to_string())?;
    if a_pos >= z_pos
        || !json.contains("\"Floats\":[[1,2]]")
        || !json.contains("\"NumInstances\":0")
    {
        return Err(format!("SimCacheJson formatting mismatch: {json}"));
    }

    let files = sc_json::FNiagaraSimCacheJson::build_folder_export(&cache)
        .ok_or_else(|| "Folder export failed".to_string())?;
    if files.len() != 3
        || files[0].relative_path != "My_Cache.json"
        || files[1].relative_path != "Frame_0/_SystemAttributes_.json"
        || files[2].relative_path != "Frame_0/Emitter_A.json"
    {
        return Err(format!("SimCacheJson folder layout mismatch: {files:?}"));
    }
    if sc_json::FNiagaraSimCacheJson::format_di_filename_prefix("User.Grid2D") != "User-Grid2D" {
        return Err("DI filename prefix '.' -> '-' sanitization failed".to_string());
    }
    Ok(())
}
