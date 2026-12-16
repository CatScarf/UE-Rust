#[path = "niagara_baker_grid3d_reader_ndc_dbg_binding_mem_report.rs"]
mod niagara_baker_grid3d_reader_ndc_dbg_binding_mem_report;
use niagara::compiled_data::FNiagaraVariableBase;
use niagara::data_set_accessor::store_half;
use niagara::ndi_render_target_sim_cache_data as rt_cache;
use niagara::niagara_data_interface_array_spawn_burst as burst_di;
use niagara::niagara_data_interface_skeletal_mesh_connectivity as skel_conn;
use niagara::niagara_stateless_common::{
    ENiagaraCoordinateSpace, FNiagaraStatelessGlobals, STATELESS_FEATURE_EXECUTE_CPU,
    STATELESS_FEATURE_EXECUTE_GPU,
};
use niagara::niagara_stateless_draw_debug_context as dbg_ctx;
use niagara::niagara_stateless_emitter_template as sl_tpl;
use ue_core::transform::{FQuat, FTransform};

/// Execute unit tests for skeletal connectivity, stateless template, RT SimCache, array spawn burst, and debug draw.
pub fn run() -> Result<(), String> {
    test_skeletal_mesh_connectivity()?;
    test_stateless_emitter_template()?;
    test_render_target_sim_cache_data()?;
    test_array_spawn_burst()?;
    test_stateless_draw_debug_context()?;
    niagara_baker_grid3d_reader_ndc_dbg_binding_mem_report::run()?;
    Ok(())
}

/// Verify adjacency buffer area sorting, co-located sibling copying, 16-bit packing, and GPU ref-counting.
fn test_skeletal_mesh_connectivity() -> Result<(), String> {
    // Vertex 0 and vertex 4 share position [0,0,0]; tri 1 (area 2.0) is larger than tri 0 (area 0.5).
    let lod = skel_conn::FSkelMeshConnectivityLodInput {
        positions: vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [2.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [0.0, 2.0, 0.0],
        ],
        indices: vec![0, 1, 2, 4, 3, 5],
        allow_cpu_access: true,
    };
    if !skel_conn::FSkeletalMeshConnectivity::is_valid_mesh_object(Some(&lod)) {
        return Err("Expected valid LOD input with CPU access".to_string());
    }

    let mut conn = skel_conn::FSkeletalMeshConnectivity::new(10, "/Game/SK_Hero", 0);
    let usage = skel_conn::FSkeletalMeshConnectivityUsage {
        requires_cpu_access: false,
        requires_gpu_access: true,
    };
    conn.register_user(
        usage,
        Some(&lod),
        skel_conn::ENDISkelMeshAdjacencyTriangleIndexFormat::Half,
    );
    let proxy = conn
        .proxy
        .as_ref()
        .ok_or_else(|| "Expected GPU proxy after RegisterUser".to_string())?;
    // Larger triangle (1) must sort ahead of smaller triangle (0) for BOTH vertex 0 and co-located sibling vertex 4.
    if proxy.read_adjacent_triangle(0, 0) != Some(1)
        || proxy.read_adjacent_triangle(0, 1) != Some(0)
        || proxy.read_adjacent_triangle(4, 0) != Some(1)
        || proxy.read_adjacent_triangle(4, 1) != Some(0)
        || proxy.read_adjacent_triangle(0, 2).is_some()
    {
        return Err("Adjacency area sort or co-located sibling copy mismatch".to_string());
    }
    conn.unregister_user(usage);
    if !conn.can_be_destroyed() || conn.proxy.is_some() {
        return Err("Expected proxy release when GPU user count reaches zero".to_string());
    }
    Ok(())
}

/// Verify stateless template module filtering, GPU vs CPU variable collection, default 25 modules, and param writes.
fn test_stateless_emitter_template() -> Result<(), String> {
    let globals = FNiagaraStatelessGlobals::default();
    let default_tpl = sl_tpl::build_default_stateless_emitter_template(&globals);
    if default_tpl.modules.len() != 25
        || !sl_tpl::UNiagaraStatelessEmitterTemplate::is_exposed_to_library(&[
            default_tpl.get_asset_registry_tag()
        ])
    {
        return Err("Default stateless template module count or library tag mismatch".to_string());
    }

    let mut tpl = sl_tpl::UNiagaraStatelessEmitterTemplate {
        name: "CustomTpl".to_string(),
        modules: vec![
            sl_tpl::FStatelessTemplateModuleSpec {
                class_name: "Invalid".to_string(),
                is_valid_stateless_module: false,
                feature_mask: STATELESS_FEATURE_EXECUTE_GPU,
                output_variables: Vec::new(),
                shader_parameter_bytes: 16,
            },
            sl_tpl::FStatelessTemplateModuleSpec {
                class_name: "GpuMod".to_string(),
                is_valid_stateless_module: true,
                feature_mask: STATELESS_FEATURE_EXECUTE_GPU,
                output_variables: vec![FNiagaraVariableBase {
                    name: "Color".to_string(),
                    type_name: "Color".to_string(),
                    ..Default::default()
                }],
                shader_parameter_bytes: 16,
            },
            sl_tpl::FStatelessTemplateModuleSpec {
                class_name: "CpuOnlyMod".to_string(),
                is_valid_stateless_module: true,
                feature_mask: STATELESS_FEATURE_EXECUTE_CPU,
                output_variables: vec![FNiagaraVariableBase {
                    name: "Scale".to_string(),
                    type_name: "Vec3".to_string(),
                    ..Default::default()
                }],
                shader_parameter_bytes: 0,
            },
        ],
        ..Default::default()
    };
    tpl.init_modules_and_attributes(&globals);
    if tpl.modules.len() != 2
        || tpl.implicit_variables.len() != 2
        || tpl.module_variables.len() != 2
        || tpl.num_shader_output_variables != 3
    {
        return Err("Template variable/module filtering mismatch".to_string());
    }
    let off = tpl
        .particle_output_components_byte_offset
        .ok_or_else(|| "Missing ParticleOutputComponents offset".to_string())?;
    let mut param_buf = vec![0u8; off + 16];
    let written = tpl.set_shader_parameters(&mut param_buf, &[10, 20, 30])?;
    let first_val = i32::from_le_bytes([
        param_buf[off],
        param_buf[off + 1],
        param_buf[off + 2],
        param_buf[off + 3],
    ]);
    if written != 3 || first_val != 10 {
        return Err("SetShaderParameters wrote unexpected offsets".to_string());
    }
    Ok(())
}

/// Verify NDIRenderTargetSimCacheData pixel conversion, strided copy, frame compare, and JSON output.
fn test_render_target_sim_cache_data() -> Result<(), String> {
    let mut pixels = Vec::new();
    for &v in &[1.0f32, 0.5, 0.25, 1.0, 0.0, 1.0, 0.5, 1.0] {
        pixels.extend_from_slice(&store_half(v).to_le_bytes());
    }
    let mut c1 = rt_cache::UNDIRenderTargetSimCacheData {
        compression_type: "None".to_string(),
        ..Default::default()
    };
    c1.set_pixel_data(
        0,
        [2, 1, 1],
        rt_cache::ENDIRenderTargetPixelFormat::FloatRGBA,
        &pixels,
    );
    let mut c2 = c1.clone();
    c1.compare_frame(&mut c2, 0, Some(1e-3))?;

    // Strided copy with larger row pitch (24 bytes vs 16 bytes source).
    let mut dest = vec![0u8; 24];
    c1.get_pixel_data_strided(0, &mut dest, 24, 24)?;
    if dest[..16] != pixels[..16] {
        return Err("Strided render target pixel copy mismatch".to_string());
    }

    let json = c1
        .frame_to_json(0, Some("User-RT"))
        .ok_or_else(|| "Expected FrameToJson output".to_string())?;
    if !json.contains("\"PixelFormat\":\"PF_FloatRGBA\"")
        || !json.contains("\"TextureData\":\"User-RT.exr\"")
    {
        return Err(format!("RenderTarget FrameToJson mismatch: {json}"));
    }

    // Mutate pixel 1 to trigger CompareFrame failure.
    let mut bad = pixels.clone();
    bad[8..10].copy_from_slice(&store_half(2.0).to_le_bytes());
    c2.set_pixel_data(
        0,
        [2, 1, 1],
        rt_cache::ENDIRenderTargetPixelFormat::FloatRGBA,
        &bad,
    );
    if c1.compare_frame(&mut c2, 0, Some(1e-3)).is_ok() {
        return Err("CompareFrame should reject differing pixel".to_string());
    }
    Ok(())
}

/// Verify UNiagaraDataInterfaceArraySpawnBurst time windowing, probability gating, max range, and scale floor.
fn test_array_spawn_burst() -> Result<(), String> {
    let sig = burst_di::UNiagaraDataInterfaceArraySpawnBurst::get_process_spawns_infos_signature();
    if sig.name != burst_di::NAME_PROCESS_SPAWNS_INFOS || sig.input_types.len() != 7 {
        return Err("ProcessSpawnsInfos signature mismatch".to_string());
    }
    let mut di = burst_di::UNiagaraDataInterfaceArraySpawnBurst::default();
    di.set_array_data(vec![
        burst_di::FNiagaraArraySpawnBurstEntry {
            spawn_count: 5,
            spawn_time: 0.1,
            spawn_group: 1,
            ..Default::default()
        },
        burst_di::FNiagaraArraySpawnBurstEntry {
            spawn_count: 10,
            spawn_count_max: 14,
            spawn_count_max_enabled: true,
            spawn_time: 0.55,
            spawn_probability_enabled: true,
            spawn_probability: 0.8,
            spawn_group: 2,
        },
        burst_di::FNiagaraArraySpawnBurstEntry {
            spawn_count: 3,
            spawn_time: 0.58,
            spawn_probability_enabled: true,
            spawn_probability: 0.2,
            spawn_group: 3,
            ..Default::default()
        },
    ]);

    let mut out = Vec::new();
    // Window [0.5, 0.6): entry 0 is past (<0 => has_remaining=true per UE6), entry 1 spawns, entry 2 fails prob (0.5 >= 0.2).
    let res = di.vm_process_spawns_infos(true, 0.6, 0.1, 0.5, || 0.5, &mut out);
    if !res.did_spawn || !res.has_remaining_spawn_infos || out.len() != 1 {
        return Err(format!(
            "SpawnBurst result mismatch: res={res:?} out={out:?}"
        ));
    }
    // spawn_count = 10 + floor(0.5 * 5) = 12; scaled by 0.5 = 6.
    if out[0].count != 6 || out[0].spawn_group != 2 || (out[0].interp_start_dt - 0.05).abs() > 1e-4
    {
        return Err(format!("SpawnBurst output info mismatch: {:?}", out[0]));
    }
    Ok(())
}

/// Verify FNiagaraStatelessDrawDebugContext space transforms, LWC tile offset, cylinder/circle/ring/sphere lines.
fn test_stateless_draw_debug_context() -> Result<(), String> {
    let l2w = FTransform {
        rotation: FQuat([0.0, 0.0, 0.0, 1.0]),
        translation: [dbg_ctx::UE_LWC_RENDER_TILE_SIZE + 100.0, 0.0, 0.0],
        scale: [2.0, 2.0, 2.0],
    };
    let mut ctx = dbg_ctx::FNiagaraStatelessDrawDebugContext::new(l2w, false);
    let world_p = ctx.transform_position(ENiagaraCoordinateSpace::Simulation, [5.0, 0.0, 0.0]);
    if (world_p[0] - (dbg_ctx::UE_LWC_RENDER_TILE_SIZE + 5.0)).abs() > 1e-4 {
        return Err(format!("LWC tile offset mismatch: {world_p:?}"));
    }
    let local_p = ctx.transform_position(ENiagaraCoordinateSpace::Local, [5.0, 0.0, 0.0]);
    if (local_p[0] - (dbg_ctx::UE_LWC_RENDER_TILE_SIZE + 110.0)).abs() > 1e-4 {
        return Err(format!("Local space debug transform mismatch: {local_p:?}"));
    }

    let id = FQuat([0.0, 0.0, 0.0, 1.0]);
    ctx.draw_cylinder(
        [0.0, 0.0, 0.0],
        id,
        [1.0, 1.0, 1.0],
        10.0,
        2.0,
        0.5,
        [255; 4],
    );
    if ctx.lines.len() != 36 {
        return Err(format!(
            "Expected 36 cylinder lines, got {}",
            ctx.lines.len()
        ));
    }
    ctx.lines.clear();
    ctx.draw_circle([0.0, 0.0, 0.0], id, [1.0, 1.0, 1.0], 5.0, [255; 4]);
    if ctx.lines.len() != 16 {
        return Err(format!("Expected 16 circle lines, got {}", ctx.lines.len()));
    }
    ctx.lines.clear();
    ctx.draw_ring(
        [0.0, 0.0, 0.0],
        id,
        [1.0, 1.0, 1.0],
        2.0,
        5.0,
        0.25,
        [255; 4],
    );
    if ctx.lines.len() != 34 {
        return Err(format!(
            "Expected 34 capped ring lines, got {}",
            ctx.lines.len()
        ));
    }
    ctx.lines.clear();
    // 0 kept axes -> single center crosshair marker (3 lines).
    ctx.draw_sphere([0.0, 0.0, 0.0], id, [1.0, 1.0, 1.0], 10.0, 0x00, [255; 4]);
    if ctx.lines.len() != 3 {
        return Err(format!(
            "Expected 3 marker lines for zero-axis sphere, got {}",
            ctx.lines.len()
        ));
    }
    Ok(())
}
