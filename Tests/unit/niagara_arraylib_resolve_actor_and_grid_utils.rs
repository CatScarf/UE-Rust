#[path = "niagara_gpu_tick_readback_and_solver.rs"]
mod niagara_gpu_tick_readback_and_solver;
use niagara::niagara_data_interface_actor_component::{
    ENDIActorComponentSourceMode, FActorComponentResolveContext, FActorComponentSnapshot,
    UNiagaraDataInterfaceActorComponent,
};
use niagara::niagara_data_interface_array_function_library::{
    FNDIArrayParameterOwner, FNiagaraArrayVariant, UNiagaraDataInterfaceArrayFunctionLibrary,
};
use niagara::niagara_data_interface_grid3d_collection_utils::{
    EGridAttributeRetrievalMode, FGrid3DAttributeHelper, FGrid3DCollectionAttributeHlslWriter,
};
use niagara::niagara_resolve_di_helpers as di_resolve;
use niagara::volume_cache::{
    FOpenVDBCacheData, FVolume3DTextureTarget, FVolumeCacheFileFrame, UVolumeCache,
    prune_dense_image_to_sparse_voxels,
};

/// Execute unit tests for array library, DI resolver, ActorComponent DI, VolumeCache, and Grid3D utils.
pub fn run() -> Result<(), String> {
    test_array_function_library()?;
    test_resolve_di_helpers()?;
    test_actor_component_di()?;
    test_volume_cache()?;
    test_grid3d_collection_utils()?;
    niagara_gpu_tick_readback_and_solver::run()?;
    Ok(())
}

/// Verify LWC position/matrix rebasing, size-to-fit writes, and type overloads in ArrayFunctionLibrary.
fn test_array_function_library() -> Result<(), String> {
    let mut owner = FNDIArrayParameterOwner::new("NS_Test", [1000.0, 2000.0, 3000.0]);
    owner.register_array("Weights", FNiagaraArrayVariant::Float(Vec::new()));
    owner.register_array("Positions", FNiagaraArrayVariant::Position(Vec::new()));
    owner.register_array("Matrices", FNiagaraArrayVariant::Matrix(Vec::new()));
    owner.register_array("Bytes", FNiagaraArrayVariant::UInt8(Vec::new()));

    UNiagaraDataInterfaceArrayFunctionLibrary::set_niagara_array_float_f64(
        &mut owner,
        "Weights",
        &[1.25, 2.5],
    );
    UNiagaraDataInterfaceArrayFunctionLibrary::set_niagara_array_float_value(
        &mut owner,
        "User.Weights",
        4,
        9.0,
        true,
    );
    let weights =
        UNiagaraDataInterfaceArrayFunctionLibrary::get_niagara_array_float(&owner, "Weights");
    if weights.len() != 5 || (weights[4] - 9.0).abs() > 1.0e-5 || (weights[1] - 2.5).abs() > 1.0e-5
    {
        return Err(format!("Unexpected float array: {weights:?}"));
    }

    UNiagaraDataInterfaceArrayFunctionLibrary::set_niagara_array_position(
        &mut owner,
        "Positions",
        &[[1010.0, 2020.0, 3030.0]],
    );
    if let Some(FNiagaraArrayVariant::Position(sim)) = owner.get_param("Positions") {
        if (sim[0][0] - 10.0).abs() > 1.0e-3 || (sim[0][2] - 30.0).abs() > 1.0e-3 {
            return Err(format!(
                "Expected LWC sim position [10,20,30], got {:?}",
                sim[0]
            ));
        }
    } else {
        return Err("Missing Positions parameter".to_string());
    }
    let world = UNiagaraDataInterfaceArrayFunctionLibrary::get_niagara_array_position_value(
        &owner,
        "Positions",
        0,
    );
    if (world[0] - 1010.0).abs() > 1.0e-3 || (world[1] - 2020.0).abs() > 1.0e-3 {
        return Err(format!("Unexpected round-trip world position: {world:?}"));
    }

    let mut mat = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [1500.0, 2500.0, 3500.0, 1.0],
    ];
    UNiagaraDataInterfaceArrayFunctionLibrary::set_niagara_array_matrix(
        &mut owner,
        "Matrices",
        &[mat],
        true,
    );
    let out_mat = UNiagaraDataInterfaceArrayFunctionLibrary::get_niagara_array_matrix_value(
        &owner, "Matrices", 0, true,
    );
    if (out_mat[3][0] - 1500.0).abs() > 1.0e-2 || (out_mat[3][2] - 3500.0).abs() > 1.0e-2 {
        return Err(format!("Matrix LWC round-trip mismatch: {:?}", out_mat[3]));
    }
    mat[3][0] = 42.0;
    UNiagaraDataInterfaceArrayFunctionLibrary::set_niagara_array_matrix_value(
        &mut owner, "Matrices", 0, mat, false, false,
    );
    let no_rebase = UNiagaraDataInterfaceArrayFunctionLibrary::get_niagara_array_matrix_value(
        &owner, "Matrices", 0, false,
    );
    if (no_rebase[3][0] - 42.0).abs() > 1.0e-3 {
        return Err("Non-rebased matrix mismatch".to_string());
    }

    UNiagaraDataInterfaceArrayFunctionLibrary::set_niagara_array_uint8(
        &mut owner,
        "Bytes",
        &[7, 255],
    );
    if UNiagaraDataInterfaceArrayFunctionLibrary::get_niagara_array_uint8(&owner, "Bytes")
        != vec![7, 255]
    {
        return Err("UInt8 array round-trip mismatch".to_string());
    }
    Ok(())
}

/// Verify transitive DI binding compaction, user param linking, NPC preservation, and GPU internal sync.
fn test_resolve_di_helpers() -> Result<(), String> {
    let sys = di_resolve::FResolveSystemInput {
        user_parameters: vec![di_resolve::FUserParameterDIEntry {
            variable: di_resolve::FNiagaraVariableKey::new("Grid2D", "User.MyGrid"),
            offset: 3,
            data_interface_id: 777,
            content_hash: 0xAA,
        }],
        system_spawn_script: Some(di_resolve::FResolveScriptInput {
            usage: "SystemSpawn".to_string(),
            usage_id: 1,
            cached_default_data_interfaces: vec![di_resolve::FNiagaraScriptDataInterfaceInfo {
                name: "SysGrid".to_string(),
                compile_name: "SysGrid".to_string(),
                type_name: "Grid2D".to_string(),
                user_ptr_idx: 0,
                registered_parameter_map_read: "User.MyGrid".to_string(),
                registered_parameter_map_write: "System.SharedGrid".to_string(),
                source_emitter_name: String::new(),
                data_interface_id: 100,
                content_hash: 0xAA,
            }],
        }),
        system_update_script: None,
        emitters: vec![di_resolve::FResolveEmitterInput {
            emitter_id: 10,
            unique_instance_name: "Spark".to_string(),
            b_is_enabled: true,
            b_interpolated_spawning: true,
            sim_target_is_gpu: true,
            spawn_script: Some(di_resolve::FResolveScriptInput {
                usage: "ParticleSpawn".to_string(),
                usage_id: 2,
                cached_default_data_interfaces: vec![di_resolve::FNiagaraScriptDataInterfaceInfo {
                    name: "LocalCurve".to_string(),
                    compile_name: "LocalCurve".to_string(),
                    type_name: "Curve".to_string(),
                    user_ptr_idx: 0,
                    registered_parameter_map_read: String::new(),
                    registered_parameter_map_write: String::new(),
                    source_emitter_name: "Spark".to_string(),
                    data_interface_id: 200,
                    content_hash: 1,
                }],
            }),
            update_script: Some(di_resolve::FResolveScriptInput {
                usage: "ParticleUpdate".to_string(),
                usage_id: 3,
                cached_default_data_interfaces: vec![
                    di_resolve::FNiagaraScriptDataInterfaceInfo {
                        name: "LocalCurve".to_string(),
                        compile_name: "LocalCurve".to_string(),
                        type_name: "Curve".to_string(),
                        user_ptr_idx: 0,
                        registered_parameter_map_read: String::new(),
                        registered_parameter_map_write: String::new(),
                        source_emitter_name: "Spark".to_string(),
                        data_interface_id: 300,
                        content_hash: 1,
                    },
                    di_resolve::FNiagaraScriptDataInterfaceInfo {
                        name: "NPC.GlobalWind".to_string(),
                        compile_name: "GlobalWind".to_string(),
                        type_name: "VectorField".to_string(),
                        user_ptr_idx: 1,
                        registered_parameter_map_read: String::new(),
                        registered_parameter_map_write: String::new(),
                        source_emitter_name: String::new(),
                        data_interface_id: 400,
                        content_hash: 2,
                    },
                    di_resolve::FNiagaraScriptDataInterfaceInfo {
                        name: "ReadGrid".to_string(),
                        compile_name: "ReadGrid".to_string(),
                        type_name: "Grid2D".to_string(),
                        user_ptr_idx: 2,
                        registered_parameter_map_read: "System.SharedGrid".to_string(),
                        registered_parameter_map_write: String::new(),
                        source_emitter_name: String::new(),
                        data_interface_id: 100,
                        content_hash: 0xAA,
                    },
                ],
            }),
            gpu_script: Some(di_resolve::FResolveScriptInput {
                usage: "ParticleGPUComputeScript".to_string(),
                usage_id: 4,
                cached_default_data_interfaces: vec![di_resolve::FNiagaraScriptDataInterfaceInfo {
                    name: "LocalCurve".to_string(),
                    compile_name: "LocalCurve".to_string(),
                    type_name: "Curve".to_string(),
                    user_ptr_idx: 0,
                    registered_parameter_map_read: String::new(),
                    registered_parameter_map_write: String::new(),
                    source_emitter_name: "Spark".to_string(),
                    data_interface_id: 999,
                    content_hash: 1,
                }],
            }),
            event_scripts: Vec::new(),
            sim_stage_scripts: Vec::new(),
        }],
    };

    let (resolved, errors) = di_resolve::resolve_dis(&sys);
    if !errors.is_empty() {
        return Err(format!("Unexpected resolve_dis errors: {errors:?}"));
    }
    let update = resolved
        .get(&di_resolve::FNiagaraScriptDataKey {
            emitter_id: 10,
            usage: "ParticleUpdate".to_string(),
            usage_id: 3,
        })
        .ok_or_else(|| "Missing ParticleUpdate resolved data".to_string())?;
    if update.resolved_data_interfaces[1].b_is_internal
        || update.resolved_data_interfaces[1].resolved_variable.name != "NPC.GlobalWind"
    {
        return Err("NPC DI should remain external without Internal. prefix".to_string());
    }
    if update.resolved_data_interfaces[2].resolved_data_interface_id != 777
        || update.resolved_user_data_interface_bindings.len() != 1
        || update.resolved_user_data_interface_bindings[0].user_parameter_index != 3
    {
        return Err(format!(
            "Transitive User.MyGrid resolution failed: {update:?}"
        ));
    }
    let spawn = resolved
        .get(&di_resolve::FNiagaraScriptDataKey {
            emitter_id: 10,
            usage: "ParticleSpawn".to_string(),
            usage_id: 2,
        })
        .ok_or_else(|| "Missing ParticleSpawn resolved data".to_string())?;
    if spawn.resolved_data_interfaces[0].resolved_data_interface_id != 300 {
        return Err("Interpolated spawn should sync internal DI from Update".to_string());
    }
    let gpu = resolved
        .get(&di_resolve::FNiagaraScriptDataKey {
            emitter_id: 10,
            usage: "ParticleGPUComputeScript".to_string(),
            usage_id: 4,
        })
        .ok_or_else(|| "Missing GPU resolved data".to_string())?;
    if !gpu.sim_target_is_gpu || gpu.resolved_data_interfaces[0].resolved_data_interface_id != 300 {
        return Err("GPU compute script should sync internal DI".to_string());
    }
    Ok(())
}

/// Verify ActorComponent resolution priority, LWC rebasing, tick group calculation, and RT transfer.
fn test_actor_component_di() -> Result<(), String> {
    let mut di = UNiagaraDataInterfaceActorComponent {
        source_mode: ENDIActorComponentSourceMode::LocalPlayer,
        local_player_index: 1,
        b_require_current_frame_data: true,
        ..Default::default()
    };
    let lp1 = FActorComponentSnapshot {
        translation: [1050.0, 2025.0, 3005.0],
        rotation: [0.0, 0.0, 0.0, 1.0],
        scale: [2.0, 2.0, 2.0],
        velocity: [10.0, -5.0, 0.0],
        tick_group: 1,
        end_tick_group: 2,
    };
    let ctx = FActorComponentResolveContext {
        attach_parent: None,
        local_players: vec![(1, lp1)],
        user_param_binding: None,
        source_actor_ref: None,
        system_lwc_tile_origin: [1000.0, 2000.0, 3000.0],
    };
    di.init_per_instance_data(5, &ctx);
    di.per_instance_tick(5, &ctx);

    let (valid, pos, _, scale) = di.vm_get_transform(5);
    if !valid || (pos[0] - 50.0).abs() > 1.0e-3 || (scale[0] - 2.0).abs() > 1.0e-3 {
        return Err(format!(
            "Unexpected actor transform: valid={valid}, pos={pos:?}, scale={scale:?}"
        ));
    }
    if di.calculate_tick_group(5, 0, 4) != 3 {
        return Err("Expected tick group max(1, 2) + 1 = 3".to_string());
    }
    let gt_data = di
        .provide_per_instance_data_for_rt(5)
        .ok_or_else(|| "Missing GT->RT snapshot".to_string())?;
    di.proxy.consume_per_instance_data_from_gt(5, gt_data);
    let params = di.set_shader_parameters(5);
    if params.valid != 1
        || (params.matrix[3][0] - 50.0).abs() > 1.0e-3
        || (params.velocity[0] - 10.0).abs() > 1.0e-3
    {
        return Err(format!(
            "Unexpected ActorComponent shader params: {params:?}"
        ));
    }
    di.destroy_per_instance_data(5);
    Ok(())
}

/// Verify VolumeCache FIFO memory eviction, pitched 3D upload, and sparse pruning.
fn test_volume_cache() -> Result<(), String> {
    let mut vc = UVolumeCache {
        file_path: "/Caches//Smoke_{FrameIndex}.vdb".to_string(),
        resolution: [2, 2, 1],
        frame_range_start: 1,
        frame_range_end: 2,
        ..Default::default()
    };
    if vc.get_asset_path(7) != "/Caches/Smoke_007.vdb" {
        return Err(format!("Unexpected asset path: {}", vc.get_asset_path(7)));
    }
    vc.init_data();
    if let Some(cache) = vc.cached_volume_files.as_mut() {
        cache.max_cpu_memory_mb = 2;
    }
    let make_frame = |val: f32, mb: usize| {
        let mut f = FVolumeCacheFileFrame::new([2, 2, 1], vec![[val, 0.0, 0.0, 1.0]; 4]);
        f.mem_usage_bytes = mb * 1_000_000;
        f
    };
    if !vc.load_file(1, |_, _| Some(make_frame(1.0, 2))) {
        return Err("Load frame 1 failed".to_string());
    }
    if !vc.load_file(2, |_, _| Some(make_frame(2.0, 2))) {
        return Err("Load frame 2 failed".to_string());
    }
    let cache = vc
        .cached_volume_files
        .as_ref()
        .ok_or_else(|| "Missing cache data".to_string())?;
    if cache.loaded_grids.contains_key(&1) || !cache.loaded_grids.contains_key(&2) {
        return Err("FIFO memory budget eviction did not evict oldest frame 1".to_string());
    }
    let mut target = FVolume3DTextureTarget::new([2, 2, 1], 12, 24);
    if !cache.fill_3d_texture_render_thread(2, &mut target) {
        return Err("Fill3DTexture_RenderThread failed".to_string());
    }
    if (target.data[0] - 2.0).abs() > 1.0e-5 || (target.data[12] - 2.0).abs() > 1.0e-5 {
        return Err(format!(
            "Pitched 3D copy mismatch: {:?}",
            &target.data[..16]
        ));
    }
    let sparse = prune_dense_image_to_sparse_voxels(
        [2, 1, 1],
        &[[0.0, 0.0, 0.0, 0.0], [1.0, 2.0, 3.0, 4.0]],
    );
    if sparse.len() != 1 || sparse[0].x != 1 {
        return Err(format!("Unexpected sparse pruned voxels: {sparse:?}"));
    }
    let _ = FOpenVDBCacheData::default();
    Ok(())
}

/// Verify Grid3DCollection HLSL writer RGBA vs multi-attribute tiled modes and cubic sampling.
fn test_grid3d_collection_utils() -> Result<(), String> {
    FGrid3DCollectionAttributeHlslWriter::set_use_rgba_grid_cvar(1);
    let mut single_helper = FGrid3DAttributeHelper::default();
    single_helper.add_attribute("Velocity", 3);
    let writer = FGrid3DCollectionAttributeHlslWriter::new("Grid3D", single_helper);
    if !writer.use_rgba_grid() {
        return Err("Single 3-channel attribute should use RGBA grid".to_string());
    }
    let mut hlsl = String::new();
    if !writer.write_get_hlsl(
        EGridAttributeRetrievalMode::RGBAGrid,
        "GetVelocity_0",
        "Velocity",
        &mut hlsl,
    ) || !hlsl.contains(".rgb;")
    {
        return Err(format!("Unexpected RGBA Get HLSL: {hlsl}"));
    }
    let mut cubic_hlsl = String::new();
    if !writer.write_sample_hlsl(
        EGridAttributeRetrievalMode::RGBAGrid,
        "SampleVel_0",
        "Velocity",
        true,
        &mut cubic_hlsl,
    ) || !cubic_hlsl.contains("SampleTriCubicLagrange_Grid3D")
    {
        return Err(format!("Unexpected cubic Sample HLSL: {cubic_hlsl}"));
    }

    let mut multi_helper = FGrid3DAttributeHelper {
        use_indirection: true,
        indirection_array_name: "AttrIdx".to_string(),
        ..Default::default()
    };
    multi_helper.add_attribute("Density", 1);
    multi_helper.add_attribute("Velocity", 3);
    let multi_writer = FGrid3DCollectionAttributeHlslWriter::new("Fluid", multi_helper);
    if multi_writer.use_rgba_grid() {
        return Err("Multi-attribute layout must not use RGBA grid".to_string());
    }
    let mut idx_hlsl = String::new();
    if !multi_writer.write_attribute_get_index_hlsl(
        EGridAttributeRetrievalMode::Indirection,
        "GetVelIdx",
        "Velocity",
        &mut idx_hlsl,
    ) || !idx_hlsl.contains("AttrIdx[1]")
    {
        return Err(format!("Unexpected indirection index HLSL: {idx_hlsl}"));
    }
    Ok(())
}
