#[path = "niagara_arraylib_resolve_actor_and_grid_utils.rs"]
mod niagara_arraylib_resolve_actor_and_grid_utils;
use niagara::niagara_data_interface_async_gpu_trace::{
    ENDICollisionQueryAsyncGpuTraceProvider, FNiagaraAsyncGpuTraceProviderCapabilities,
    FNiagaraAsyncGpuTraceResult, UNiagaraDataInterfaceAsyncGpuTrace,
};
use niagara::niagara_data_interface_sparse_volume_texture::{
    FSparseVolumeTextureAsset, FSparseVolumeTextureFrameData,
    UNiagaraDataInterfaceSparseVolumeTexture,
};
use niagara::niagara_data_interface_virtual_texture::{
    ERuntimeVirtualTextureMaterialType, FRuntimeVirtualTextureAsset, FRuntimeVirtualTextureLayer,
    UNiagaraDataInterfaceVirtualTexture,
};
use niagara::niagara_data_interface_volume_cache::{
    FVolumeCacheAsset, FVolumeCacheFrame, UNiagaraDataInterfaceVolumeCache,
};
use niagara::niagara_emitter_handle::{
    ENiagaraEmitterMode, FEmitterRendererEntry, FNiagaraEmitterHandle, FNiagaraEventHandlerHandle,
    FVersionedNiagaraEmitterBinding,
};
use niagara::niagara_platform_set::FNiagaraPlatformSet;

/// Execute unit tests for async GPU trace, virtual texture, SVT, volume cache, and emitter handle.
pub fn run() -> Result<(), String> {
    test_async_gpu_trace()?;
    test_virtual_texture()?;
    test_sparse_volume_texture()?;
    test_volume_cache()?;
    test_emitter_handle()?;
    niagara_arraylib_resolve_actor_and_grid_utils::run()?;
    Ok(())
}

/// Verify provider resolution, 1-frame-latent reservation/issue/retrace, and shader params.
fn test_async_gpu_trace() -> Result<(), String> {
    let caps = FNiagaraAsyncGpuTraceProviderCapabilities {
        hw_ray_tracing_enabled: false,
        global_distance_field_enabled: true,
        provider_priority: vec![
            ENDICollisionQueryAsyncGpuTraceProvider::HWRT,
            ENDICollisionQueryAsyncGpuTraceProvider::GSDF,
        ],
    };
    let mut di = UNiagaraDataInterfaceAsyncGpuTrace {
        max_traces_per_particle: 2,
        max_retraces: 2,
        trace_provider: ENDICollisionQueryAsyncGpuTraceProvider::Default,
        ..Default::default()
    };
    if !di.can_execute_on_target(true) || di.can_execute_on_target(false) {
        return Err("AsyncGpuTrace must execute only on GPU targets".to_string());
    }
    if !di.requires_global_distance_field(&caps) || di.requires_ray_tracing_scene(&caps) {
        return Err("AsyncGpuTrace default provider should fall back to GSDF".to_string());
    }
    if caps
        .collect_warnings(ENDICollisionQueryAsyncGpuTraceProvider::HWRT)
        .is_empty()
    {
        return Err("Expected HWRT disabled warning".to_string());
    }
    if !di.init_per_instance_data(42, &["CreateAsyncRayTraceGpu"], &caps) {
        return Err("AsyncGpuTrace init failed".to_string());
    }
    di.proxy.pre_stage(42, 4);
    di.proxy.finalize_pre_stage();
    let params = di.set_shader_parameters(42, true);
    if params.max_ray_trace_count != 8 {
        return Err(format!(
            "Expected 8 max traces, got {}",
            params.max_ray_trace_count
        ));
    }

    let (q0, ok0) =
        di.proxy
            .dispatch
            .create_async_ray_trace(true, [0.0, 0.0, 0.0], [10.0, 0.0, 0.0], 7);
    if !ok0 || q0 != 0 {
        return Err("CreateAsyncRayTraceGpu failed".to_string());
    }
    let (q_res, ok_res) = di.proxy.dispatch.reserve_async_ray_trace(true, 2);
    if !ok_res || q_res != 1 {
        return Err("ReserveAsyncRayTraceGpu failed".to_string());
    }
    if !di
        .proxy
        .dispatch
        .issue_async_ray_trace(true, q_res, [0.0, 0.0, 0.0], [0.0, 10.0, 0.0], -1)
    {
        return Err("IssueAsyncRayTraceGpu failed".to_string());
    }

    // Scene has an ignored wall (group 7) at x=2 and a valid wall (group 3) at x=6.
    di.proxy.dispatch.resolve_frame(|req| {
        if req.direction[0] > 0.5 {
            if req.origin[0] < 2.0 {
                return Some(FNiagaraAsyncGpuTraceResult {
                    hit_distance: 2.0 - req.origin[0],
                    hit_position: [2.0, 0.0, 0.0],
                    hit_normal: [-1.0, 0.0, 0.0],
                    collision_group: 7,
                    b_valid: true,
                });
            }
            return Some(FNiagaraAsyncGpuTraceResult {
                hit_distance: 6.0 - req.origin[0],
                hit_position: [6.0, 0.0, 0.0],
                hit_normal: [-1.0, 0.0, 0.0],
                collision_group: 3,
                b_valid: true,
            });
        }
        None
    });

    let hit0 = di.proxy.dispatch.read_async_ray_trace(true, q0);
    if !hit0.b_valid || (hit0.hit_distance - 6.0).abs() > 0.01 || hit0.collision_group != 3 {
        return Err(format!("Unexpected retrace result: {hit0:?}"));
    }
    let miss1 = di.proxy.dispatch.read_async_ray_trace(true, q_res);
    if miss1.b_valid {
        return Err("Expected miss for query 1".to_string());
    }

    let mut ver = 0u32;
    if !UNiagaraDataInterfaceAsyncGpuTrace::upgrade_function_version(
        "ReadAsyncRayTraceGpu",
        &mut ver,
    ) || ver != 1
    {
        return Err("Function upgrade failed".to_string());
    }
    di.destroy_per_instance_data(42);
    Ok(())
}

/// Verify RVT layer mask, LWC origin rebasing, world height unpacking, and function upgrades.
fn test_virtual_texture() -> Result<(), String> {
    let layer0 = FRuntimeVirtualTextureLayer {
        width: 2,
        height: 2,
        texels: vec![
            [0.25, 0.0, 0.0, 1.0],
            [0.75, 0.0, 0.0, 1.0],
            [0.25, 0.0, 0.0, 1.0],
            [0.75, 0.0, 0.0, 1.0],
        ],
        is_srgb: false,
        texture_uniforms: [1, 2, 3, 4],
    };
    let asset = FRuntimeVirtualTextureAsset {
        material_type: ERuntimeVirtualTextureMaterialType::WorldHeight,
        page_table_uniforms: [[10, 20, 30, 40], [50, 60, 70, 80]],
        uv_uniforms: [
            [1000.0, 2000.0, 0.0, 1.0],
            [0.01, 0.0, 0.0, 0.0],
            [0.0, 0.01, 0.0, 0.0],
        ],
        world_height_unpack: [500.0, -100.0],
        layers: [Some(layer0), None, None],
    };
    let mut di = UNiagaraDataInterfaceVirtualTexture::default();
    di.set_texture(Some(asset));
    di.init_per_instance_data(7);
    di.per_instance_tick(7, None);

    let params = di.set_shader_parameters(7, [900.0, 1900.0, 0.0]);
    if params.valid_layers_mask != 1 {
        return Err(format!(
            "Expected layer mask 1, got {}",
            params.valid_layers_mask
        ));
    }
    if (params.uv_uniforms[0][0] - 100.0).abs() > 1.0e-3
        || (params.uv_uniforms[0][1] - 100.0).abs() > 1.0e-3
    {
        return Err(format!("LWC rebase mismatch: {:?}", params.uv_uniforms[0]));
    }
    let valid = di.get_attributes_valid(7);
    if !valid.world_height_valid || valid.base_color_valid {
        return Err("WorldHeight attributes valid mismatch".to_string());
    }
    let sample = di.sample_rvt(7, [1050.0, 2050.0, 0.0]);
    if !sample.inside_volume || (sample.world_height - 150.0).abs() > 1.0e-2 {
        return Err(format!("Unexpected RVT sample: {sample:?}"));
    }
    let outside = di.sample_rvt(7, [1200.0, 2050.0, 0.0]);
    if outside.inside_volume {
        return Err("Expected outside volume sample".to_string());
    }

    let mut outputs = vec!["BaseColor".to_string()];
    let mut ver = 0u32;
    if !UNiagaraDataInterfaceVirtualTexture::upgrade_function_outputs(
        "SampleRVT",
        &mut ver,
        &mut outputs,
    ) || outputs.first().map(String::as_str) != Some("InsideVolume")
        || outputs.last().map(String::as_str) != Some("Mask4")
    {
        return Err(format!("Unexpected upgraded RVT outputs: {outputs:?}"));
    }
    di.destroy_per_instance_data(7);
    Ok(())
}

/// Verify SVT frame requests, dirty RT push gating, mip dimensions, and trilinear sampling.
fn test_sparse_volume_texture() -> Result<(), String> {
    let frame0 = FSparseVolumeTextureFrameData {
        resolution: [2, 2, 2],
        mip_levels: 2,
        packed_uniforms_0: [1, 2, 3, 4],
        packed_uniforms_1: [5, 6, 7, 8],
        attributes_a: vec![[1.0, 0.0, 0.0, 1.0]; 8],
        attributes_b: vec![[0.0, 2.0, 0.0, 1.0]; 8],
    };
    let mut frame1 = frame0.clone();
    frame1.attributes_a = vec![[3.0, 0.0, 0.0, 1.0]; 8];
    let asset = FSparseVolumeTextureAsset {
        frames: vec![frame0, frame1],
    };
    let mut di = UNiagaraDataInterfaceSparseVolumeTexture::default();
    di.set_texture(Some(asset));
    di.init_per_instance_data(11);
    di.per_instance_tick(11, None);
    di.per_instance_tick(11, None); // unchanged -> should not re-push RT

    let updates_first = di
        .proxy
        .instance_data_rt
        .get(&11)
        .map(|rt| rt.rt_update_count)
        .unwrap_or(0);
    if updates_first != 1 {
        return Err(format!("Expected 1 RT update, got {updates_first}"));
    }
    let dims = di.vm_get_texture_dimensions(11, &[0, 1, 5]);
    if dims != vec![[2, 2, 2], [1, 1, 1], [1, 1, 1]] {
        return Err(format!("Unexpected SVT mip dims: {dims:?}"));
    }
    if di.vm_get_num_frames(11) != 2 || di.vm_get_num_mip_levels(11) != 2 {
        return Err("Unexpected SVT frame or mip counts".to_string());
    }
    di.vm_request_sparse_volume_texture_frame(11, 24.0, 1.0);
    di.per_instance_tick(11, None);
    let (a, b) = di.sample_sparse_volume_texture(11, [0.5, 0.5, 0.5]);
    if (a[0] - 3.0).abs() > 1.0e-4 || (b[1] - 2.0).abs() > 1.0e-4 {
        return Err(format!(
            "Unexpected SVT sampled attributes: a={a:?}, b={b:?}"
        ));
    }
    let params = di.set_shader_parameters(11);
    if params.texture_size != [2, 2, 2] || params.num_frames != 2 {
        return Err(format!("Unexpected SVT shader params: {params:?}"));
    }
    di.destroy_per_instance_data(11);
    Ok(())
}

/// Verify VolumeCache GT->RT transfer, PreStage fill gating, voxel sampling, and path formatting.
fn test_volume_cache() -> Result<(), String> {
    let mut cache = FVolumeCacheAsset {
        resolution: [2, 2, 2],
        ..Default::default()
    };
    cache.frames.insert(
        5,
        FVolumeCacheFrame {
            resolution: [2, 2, 2],
            voxels: vec![[0.5, 1.5, 2.5, 1.0]; 8],
        },
    );
    let mut di = UNiagaraDataInterfaceVolumeCache {
        volume_cache: Some(cache),
        ..Default::default()
    };
    di.init_per_instance_data(99);
    di.set_frame(99, 5);
    di.read_file(99, true);
    if let Some(gt) = di.provide_per_instance_data_for_rt(99) {
        di.proxy.consume_per_instance_data_from_gt(99, &gt);
    }
    di.proxy.pre_stage(99, false);
    if di.set_shader_parameters(99).has_resolved_texture {
        return Err("Non-input stage should not fill volume cache texture".to_string());
    }
    di.proxy.pre_stage(99, true);
    let params = di.set_shader_parameters(99);
    if !params.has_resolved_texture || params.texture_size != [2.0, 2.0, 2.0] {
        return Err(format!("Unexpected volume cache shader params: {params:?}"));
    }
    let val = di.sample_current_frame_value(99, [0.5, 0.5, 0.5]);
    if (val[1] - 1.5).abs() > 1.0e-4 {
        return Err(format!("Unexpected volume cache sample: {val:?}"));
    }
    let unit = di.index_to_unit(99, [0.0, 1.0, 0.0]);
    if (unit[0] - 0.25).abs() > 1.0e-4 || (unit[1] - 0.75).abs() > 1.0e-4 {
        return Err(format!("Unexpected IndexToUnit result: {unit:?}"));
    }
    let path = UNiagaraDataInterfaceVolumeCache::get_asset_path(
        "/Saved/",
        "{SavedDir}//Caches/Sim_{FrameIndex}.vdb",
        7,
    );
    if path != "/Saved/Caches/Sim_007.vdb" {
        return Err(format!("Unexpected volume cache asset path: {path}"));
    }
    di.destroy_per_instance_data(99);
    Ok(())
}

/// Verify emitter handle uniqueness, enable/compile gating, scalability, mode switching, and renderers.
fn test_emitter_handle() -> Result<(), String> {
    if FNiagaraEmitterHandle::invalid().is_valid() {
        return Err("Invalid handle reported valid".to_string());
    }
    let mut ps = FNiagaraPlatformSet::with_quality_mask(0b1100); // quality levels 2 & 3 only
    ps.set_enabled_for_effect_quality(0, false);
    let binding = FVersionedNiagaraEmitterBinding {
        emitter_name: "SmokeEmitter".to_string(),
        unique_emitter_name: "SmokeEmitter".to_string(),
        version_guid: 0xABCD_1234,
        versioning_enabled: true,
        parent_emitter_name: Some("BaseSmoke".to_string()),
        platform_set: ps,
        renderers: vec![
            FEmitterRendererEntry {
                renderer_name: "Sprites".to_string(),
                b_is_enabled: true,
            },
            FEmitterRendererEntry {
                renderer_name: "DisabledRibbon".to_string(),
                b_is_enabled: false,
            },
            FEmitterRendererEntry {
                renderer_name: "Lights".to_string(),
                b_is_enabled: true,
            },
        ],
        event_handlers: vec![FNiagaraEventHandlerHandle {
            script_name: "OnCollision".to_string(),
            source_event_name: "CollisionEvent".to_string(),
            valid: true,
        }],
        scripts_synchronized: true,
        compile_results_invalidated: false,
    };
    let h1 = FNiagaraEmitterHandle::new_standard(binding.clone());
    let mut h2 = FNiagaraEmitterHandle::new_standard(binding);
    if !h1.is_valid() || h1.get_id() == h2.get_id() {
        return Err("Handles must have distinct valid GUIDs".to_string());
    }
    if !h2.set_name("Smoke Emitter!", std::slice::from_ref(&h1)) {
        return Err("Expected handle rename to succeed".to_string());
    }
    if h2.get_name() != "Smoke_Emitter_" {
        return Err(format!("Unexpected sanitized name: {}", h2.get_name()));
    }
    h2.set_name("SmokeEmitter", std::slice::from_ref(&h1));
    if h2.get_name() != "SmokeEmitter001" {
        return Err(format!("Expected deduplicated name, got {}", h2.get_name()));
    }
    if !h2.needs_recompile() {
        return Err("Renamed emitter should require recompile".to_string());
    }
    if h1.is_enabled_on_effect_quality_level(0) || !h1.is_enabled_on_effect_quality_level(2) {
        return Err("Quality level check mismatch".to_string());
    }
    let mut enabled_indices = Vec::new();
    h1.for_each_enabled_renderer_with_index(|r, idx| {
        enabled_indices.push((idx, r.renderer_name.clone()));
    });
    if enabled_indices != vec![(0, "Sprites".to_string()), (2, "Lights".to_string())] {
        return Err(format!("Unexpected enabled renderers: {enabled_indices:?}"));
    }
    if !h1.uses_emitter("BaseSmoke", None, true)
        || !h1.uses_emitter("SmokeEmitter", Some(0xABCD_1234), true)
        || h1.uses_emitter("SmokeEmitter", Some(0x9999), true)
    {
        return Err("UsesEmitter versioning/inheritance mismatch".to_string());
    }
    let (changed, recompile) = h2.set_is_enabled(false, true);
    if !changed || !recompile || h2.get_is_enabled() {
        return Err("SetIsEnabled transition mismatch".to_string());
    }
    if h2.is_enabled_for_target_platform(true, true, false, true) {
        return Err("Disabled handle must not be enabled for target platform".to_string());
    }
    if !h2.set_emitter_mode(ENiagaraEmitterMode::Stateless) || h2.mode_change_count() != 1 {
        return Err("SetEmitterMode to Stateless failed".to_string());
    }
    if h2.get_emitter_data().is_some() {
        return Err("Stateless mode handle must return None from get_emitter_data".to_string());
    }
    Ok(())
}
