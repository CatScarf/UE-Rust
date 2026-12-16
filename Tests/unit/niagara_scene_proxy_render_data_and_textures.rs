#[path = "niagara_array_impl_compile_util_settings_and_init.rs"]
mod niagara_array_impl_compile_util_settings_and_init;
use niagara::compiled_data::ENiagaraSimTarget;
use niagara::niagara_data_interface::FNiagaraDISetShaderParametersContext;
use niagara::niagara_data_interface_2d_array_texture as ndi_2d_arr;
use niagara::niagara_data_interface_cube_texture as ndi_cube;
use niagara::niagara_data_interface_volume_texture as ndi_vol;
use niagara::niagara_scene_proxy as scene_proxy;
use niagara::niagara_system_render_data as render_data;
use niagara::renderer_properties::ENiagaraRendererMotionVectorSetting;

/// Execute unit tests for scene proxy, system render data, and volume/2D-array/cube texture DIs.
pub fn run() -> Result<(), String> {
    test_system_render_data_and_scene_proxy()?;
    test_volume_texture_di()?;
    test_2d_array_and_cube_texture_dis()?;
    niagara_array_impl_compile_util_settings_and_init::run()?;
    Ok(())
}

/// Verify FNiagaraSystemRenderData and FNiagaraSceneProxy lifecycle, relevance, GDME, and UB cache.
fn test_system_render_data_and_scene_proxy() -> Result<(), String> {
    let mut r0 = render_data::FNiagaraManagedRenderer {
        renderer_property_id: 101,
        is_gpu_compute_sim: false,
        is_active: true,
        motion_vector_setting: ENiagaraRendererMotionVectorSetting::Precise,
        use_heterogeneous_volumes: false,
        has_lights: true,
        view_relevance: render_data::FNiagaraPrimitiveViewRelevance {
            opaque: true,
            ..Default::default()
        },
        dynamic_data_bytes: 128,
        lights: vec![render_data::FNiagaraSimpleLight {
            position: [1.0, 2.0, 3.0],
            radius: 50.0,
            color: [1.0, 0.8, 0.4],
            exponent: 2.0,
        }],
        ..Default::default()
    };
    r0.view_relevance.normal_translucency = false;

    let r1 = render_data::FNiagaraManagedRenderer {
        renderer_property_id: 202,
        is_gpu_compute_sim: true,
        is_active: true,
        motion_vector_setting: ENiagaraRendererMotionVectorSetting::Disable,
        use_heterogeneous_volumes: true,
        has_lights: false,
        view_relevance: render_data::FNiagaraPrimitiveViewRelevance {
            separate_translucency: true,
            ..Default::default()
        },
        dynamic_data_bytes: 256,
        ..Default::default()
    };

    let snapshot = render_data::FNiagaraRenderSystemSnapshot {
        is_complete: false,
        renderer_draw_order: vec![1, 0],
        renderer_post_tick_order: vec![render_data::FNiagaraRendererExecutionIndex {
            emitter_index: 0,
            emitter_renderer_index: 1,
            system_renderer_index: 1,
        }],
        renderer_completion_order: vec![render_data::FNiagaraRendererExecutionIndex {
            emitter_index: 0,
            emitter_renderer_index: 0,
            system_renderer_index: 0,
        }],
        emitters: vec![render_data::FNiagaraRenderEmitterSnapshot {
            is_enabled: true,
            is_disabled: false,
            is_disabled_from_isolation: false,
            is_complete: false,
            particle_data_initialized: true,
            enabled_renderers: vec![r0, r1],
        }],
    };

    let desc = scene_proxy::FNiagaraSceneProxyDesc {
        system_name: "NS_Fire".to_string(),
        has_component: false,
        component_materials: vec![1],
        controller_materials: vec![10, 20],
        occlusion_query_mode: scene_proxy::ENiagaraOcclusionQueryMode::Default,
        gpu_compute_tick_stage: scene_proxy::ENiagaraGpuComputeTickStage::PostInitViews,
        feature_level: render_data::ENiagaraFeatureLevel::SM6,
        system_snapshot: Some(snapshot.clone()),
        streamable_render_assets: Some(vec![scene_proxy::FNiagaraStreamableRenderAssetInfo {
            asset_id: 77,
            texel_factor: 1.5,
            packed_relative_box: 3,
        }]),
        render_custom_depth: true,
        render_in_main_pass: true,
        is_shown: true,
        casts_shadow: true,
        casts_volumetric_translucent_shadow: false,
        draws_velocity: true,
        lighting_channel_mask: 2,
        default_lighting_channel_mask: 1,
        has_custom_occlusion_bounds: true,
        is_selected: false,
    };

    let mut mats = Vec::new();
    desc.get_used_materials(&mut mats);
    if mats != vec![10, 20] {
        return Err(format!("GetUsedMaterials fallback mismatch: {mats:?}"));
    }

    let mut proxy = scene_proxy::FNiagaraSceneProxy::new(&desc);
    if proxy.supports_parallel_gdme
        || !proxy.always_has_velocity
        || !proxy.is_heterogeneous_volume
        || !proxy.implements_streamable_asset_gathering
        || proxy.can_be_occluded()
    {
        return Err("SceneProxy constructor flags or CanBeOccluded mismatch".to_string());
    }

    let view = scene_proxy::FNiagaraSceneViewContext {
        show_bounds: true,
        allow_gpu_particles: false,
        ..Default::default()
    };
    let rel = proxy.get_view_relevance(&view);
    if !rel.draw_relevance
        || !rel.dynamic_relevance
        || !rel.velocity_relevance
        || !rel.uses_lighting_channels
        || !rel.separate_translucency
    {
        return Err(format!("Unexpected ViewRelevance: {rel:?}"));
    }

    // With allow_gpu_particles=false, GPU renderer 1 is skipped and only CPU renderer 0 draws.
    let gdme = proxy.get_dynamic_mesh_elements(2, 0b10, &view);
    if gdme.drawn_renderers != vec![0]
        || gdme.rendered_bounds_views != vec![1]
        || gdme.rendered_custom_occlusion_bounds_views != vec![1]
    {
        return Err(format!("Unexpected GDME result: {gdme:?}"));
    }

    // GenerateSetDynamicDataCommands with material override and execute on RT.
    let mut cmds = render_data::FSetDynamicDataCommandList::new();
    let rd = proxy
        .get_system_render_data_mut()
        .ok_or_else(|| "Missing RenderData".to_string())?;
    rd.generate_set_dynamic_data_commands(
        &mut cmds,
        Some(&snapshot),
        &[render_data::FMaterialOverride {
            material_id: 999,
            emitter_renderer_property_id: 101,
            material_sub_index: 0,
        }],
    );
    if cmds.len() != 2 {
        return Err(format!(
            "Expected 2 dynamic data commands, got {}",
            cmds.len()
        ));
    }
    rd.execute_dynamic_data_commands_render_thread(&cmds);
    let post = rd.post_tick_renderers(&snapshot);
    let comp = rd.on_system_complete(&snapshot);
    if post != vec![1] || comp != vec![0] {
        return Err(format!(
            "PostTick/Completion order mismatch: {post:?} {comp:?}"
        ));
    }

    let mut lights = Vec::new();
    proxy.gather_simple_lights(&mut lights);
    if lights.len() != 1 || (lights[0].radius - 50.0).abs() > 1.0e-5 {
        return Err("GatherSimpleLights mismatch".to_string());
    }

    // Custom UB cache and transform change invalidation.
    let bounds = scene_proxy::FNiagaraBoundsBox {
        min: [-1.0, -1.0, -1.0],
        max: [1.0, 1.0, 1.0],
        is_valid: true,
    };
    let prev = [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 10.0, 0.0, 0.0, 1.0,
    ];
    let ub_hash = proxy
        .get_custom_uniform_buffer_resource(false, bounds, prev, false)
        .key_hash;
    let ub_hash2 = proxy
        .get_custom_uniform_buffer_resource(false, bounds, prev, false)
        .key_hash;
    if ub_hash != ub_hash2 || proxy.custom_uniform_buffers.len() != 1 {
        return Err("Custom UB cache lookup failed".to_string());
    }
    proxy.on_transform_changed(prev);
    if !proxy.custom_uniform_buffers.is_empty()
        || (proxy.local_to_world_inverse[12] + 10.0).abs() > 1.0e-5
    {
        return Err("OnTransformChanged did not invert transform or flush UBs".to_string());
    }
    Ok(())
}

/// Verify UNiagaraDataInterfaceVolumeTexture lifecycle, RDG transient cache, and black fallback.
fn test_volume_texture_di() -> Result<(), String> {
    if !ndi_vol::UNiagaraDataInterfaceVolumeTexture::can_execute_on_target(
        ENiagaraSimTarget::GPUComputeSim,
    ) || ndi_vol::UNiagaraDataInterfaceVolumeTexture::can_execute_on_target(
        ENiagaraSimTarget::CPUSim,
    ) {
        return Err("VolumeTexture sim target rule mismatch".to_string());
    }

    let mut di = ndi_vol::UNiagaraDataInterfaceVolumeTexture::default();
    di.set_texture(Some(ndi_vol::FNiagaraVolumeTextureAsset {
        asset_id: 500,
        kind: ndi_vol::EVolumeTextureKind::VolumeTexture,
        dimension: ndi_vol::ENiagaraTextureDimension::Texture3D,
        size: [8, 16, 32],
        sampler: ndi_vol::ENiagaraSamplerFilter::Trilinear,
        voxels: Vec::new(),
    }));
    di.init_per_instance_data(1);
    di.per_instance_tick(1, None);
    let dims = di.get_texture_dimensions(1);
    if dims != [8.0, 16.0, 32.0] {
        return Err(format!("VolumeTexture dims mismatch: {dims:?}"));
    }

    let ctx = FNiagaraDISetShaderParametersContext {
        resource_offsets: vec![16],
        ..Default::default()
    };
    let params = di.set_shader_parameters(1, &ctx, 16);
    if params.is_black_fallback
        || params.texture_rdg_id != 500
        || params.sampler != ndi_vol::ENiagaraSamplerFilter::Trilinear
    {
        return Err(format!("VolumeTexture shader params mismatch: {params:?}"));
    }

    // Non-final PostSimulate retains transient RDG texture; final PostSimulate clears it.
    di.proxy.post_simulate(1, false);
    if di.proxy.instance_data_rt[&1].transient_rdg_texture_id != Some(500) {
        return Err("Non-final PostSimulate should retain transient RDG handle".to_string());
    }
    di.proxy.post_simulate(1, true);
    if di.proxy.instance_data_rt[&1]
        .transient_rdg_texture_id
        .is_some()
    {
        return Err("Final PostSimulate should clear transient RDG handle".to_string());
    }
    if di.sample_volume_texture_cpu([0.5, 0.5, 0.5], 0.0) != [1.0, 0.0, 1.0, 1.0] {
        return Err("VolumeTexture CPU default sample mismatch".to_string());
    }
    Ok(())
}

/// Verify UNiagaraDataInterface2DArrayTexture and UNiagaraDataInterfaceCubeTexture.
fn test_2d_array_and_cube_texture_dis() -> Result<(), String> {
    let mut arr_di = ndi_2d_arr::UNiagaraDataInterface2DArrayTexture::default();
    arr_di.set_texture(Some(ndi_2d_arr::FNiagaraTexture2DArrayAsset {
        asset_id: 600,
        kind: ndi_2d_arr::ETexture2DArrayKind::TextureRenderTarget2DArray,
        dimension: ndi_vol::ENiagaraTextureDimension::Texture2DArray,
        size_x: 64,
        size_y: 128,
        slices: 6,
        sampler: ndi_vol::ENiagaraSamplerFilter::Bilinear,
    }));
    arr_di.init_per_instance_data(2);
    arr_di.per_instance_tick(2, None);
    if arr_di.get_texture_dimensions(2) != [64.0, 128.0, 6.0] {
        return Err("2DArrayTexture dims mismatch".to_string());
    }
    if !ndi_2d_arr::UNiagaraDataInterface2DArrayTexture::get_function_hlsl("GatherRedTexture") {
        return Err("GatherRedTexture HLSL support missing".to_string());
    }

    let mut cube_di = ndi_cube::UNiagaraDataInterfaceCubeTexture::default();
    cube_di.set_texture(Some(ndi_cube::FNiagaraCubeTextureAsset {
        asset_id: 700,
        kind: ndi_cube::ECubeTextureKind::TextureRenderTargetCube,
        dimension: ndi_vol::ENiagaraTextureDimension::TextureCube,
        size_x: 256,
        size_y: 128, // RenderTargetCube uses (SizeX, SizeX) per UE 6
        sampler: ndi_vol::ENiagaraSamplerFilter::Bilinear,
    }));
    cube_di.init_per_instance_data(3);
    cube_di.per_instance_tick(3, None);
    if cube_di.get_texture_dimensions(3) != [256, 256] {
        return Err("CubeTexture RT face dimensions must be (SizeX, SizeX)".to_string());
    }
    let ctx = FNiagaraDISetShaderParametersContext {
        resource_offsets: vec![8],
        ..Default::default()
    };
    let cube_params = cube_di.set_shader_parameters(3, &ctx, 8);
    if cube_params.is_black_fallback || cube_params.texture_rdg_id != 700 {
        return Err(format!(
            "CubeTexture shader params mismatch: {cube_params:?}"
        ));
    }
    cube_di.destroy_per_instance_data(3);
    if !cube_di.proxy.instance_data_rt.is_empty() {
        return Err("CubeTexture destroy did not clear RT state".to_string());
    }
    Ok(())
}
