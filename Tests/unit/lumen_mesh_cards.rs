use mesh_utilities::FClusteringParams;
use renderer::lumen_mesh_cards::FLumenMeshCards;
use renderer::lumen_scene::{FLumenSurfaceCacheAllocator, FLumenSurfaceMipMap};
use renderer::lumen_scene_rendering::FLumenCardRenderer;
use ue_core::transform::FTransform;

/// Exercise the real queue, trace, projection and persistent bounce barriers without a GPU.
fn check_radiosity_graph(mut settings: rhi::FRHIRadiosityParameters) -> Result<(), String> {
    use render_core::render_graph_definitions::ERHIAccess as A;
    use rhi::{ERHIRadiosityBinding as B, ERHIRadiosityPass as P, ERHIRadiosityTexture as T};
    let mut allocator = render_core::render_graph_allocator::FRDGAllocator::default();
    for filter in [0, 1, 2] {
        settings.filter_kernel = filter;
        let layout = settings
            .layout([128, 256])
            .map_err(|e| format!("Plan graph layout: {e}"))?;
        let mut stages = Vec::new();
        let mut states = [A::SRV_COMPUTE; 14];
        let mut args = A::UAV_COMPUTE;
        let mut queue = A::UAV_COMPUTE;
        let mut ordered = false;
        let result = settings
            .execute_graph(&mut allocator, layout, filter != 0, |context, cmd| {
                for barrier in context.transitions {
                    let binding = cmd
                        .binding(barrier.resource)
                        .map_err(|e| format!("Resolve test barrier: {e}"))?;
                    let current = match binding {
                        B::TileQueue => &mut queue,
                        B::Arguments => &mut args,
                        B::Texture(layer) => &mut states[layer as usize],
                    };
                    assert_eq!(*current, barrier.before.access);
                    *current = barrier.after.access;
                    if cmd.stage == P::Build && binding == B::TileQueue {
                        ordered = true;
                    }
                }
                if cmd.stage.argument_slot().is_some() {
                    assert_eq!(args, A::INDIRECT_ARGS);
                }
                for &layer in cmd.stage.outputs(settings.needs_hit_distance()) {
                    assert_eq!(states[layer as usize], A::UAV_COMPUTE);
                }
                if cmd.stage == P::Trace {
                    assert_eq!(states[T::Final as usize], A::SRV_COMPUTE);
                }
                if cmd.stage == P::Convert {
                    let input = if filter == 0 { T::Trace } else { T::Filtered };
                    assert_eq!(states[input as usize], A::SRV_COMPUTE);
                    assert!(
                        context
                            .bindings
                            .iter()
                            .any(|read| cmd.binding(read.resource) == Ok(B::Texture(input)))
                    );
                }
                stages.push(cmd.stage);
                Ok(())
            })
            .map_err(|e| format!("Run probe graph permutation {filter}: {e}"))?;
        assert_eq!(result.culled, 0);
        assert!(ordered);
        assert_eq!(stages.len(), if filter == 0 { 7 } else { 8 });
        assert_eq!(stages.contains(&P::Filter), filter != 0);
        assert_eq!(stages.last(), Some(&P::Publish));
        assert_eq!(args, A::UAV_COMPUTE);
        assert!(states.iter().all(|&state| state == A::SRV_COMPUTE));
    }
    Ok(())
}

/// Check material, shadow and sidedness flags with independent instance addressing.
fn check_hit_group_bindings() -> Result<(), String> {
    use renderer::lumen_hardware_ray_tracing_materials::FHitGroupRootConstants;
    use ue_engine::material_compiler::EBlendMode;
    let masked = FHitGroupRootConstants::from_section(
        23,
        EBlendMode::Masked { clip: 0.5 },
        true,
        true,
        false,
    )
    .map_err(|e| format!("Bind masked mesh: {e}"))?;
    assert_eq!(masked.user_data(), 0x7000_0017);
    let glass =
        FHitGroupRootConstants::from_section(2, EBlendMode::Translucent, false, false, true)
            .map_err(|e| format!("Bind moving glass: {e}"))?;
    assert_eq!(glass.user_data(), 0x8800_0002);
    let glow = FHitGroupRootConstants::from_section(3, EBlendMode::Additive, false, true, false)
        .map_err(|e| format!("Bind additive surface: {e}"))?;
    assert_eq!(glow.user_data(), 0x8000_0003);
    assert!(
        FHitGroupRootConstants::from_section(1 << 27, EBlendMode::Opaque, false, true, false)
            .is_err()
    );
    Ok(())
}

/// Check the independent light thresholds and the transition through a disabled source.
fn propagate_global_lighting_changes() {
    use renderer::lumen_scene_rendering::FLumenGlobalLightingState;
    let initial = FLumenGlobalLightingState {
        directional_light_color: Some([1., 2., 0.]),
        sky_light_color: Some([0., 0., 4.]),
    };
    let limits = FLumenGlobalLightingState {
        directional_light_color: Some([8., 0., 0.]),
        sky_light_color: Some([0., 1., 0.]),
    };
    assert!(!limits.propagates_change(initial));
    assert!(
        FLumenGlobalLightingState {
            directional_light_color: None,
            ..initial
        }
        .propagates_change(initial)
    );
    assert!(
        FLumenGlobalLightingState {
            sky_light_color: Some([0., 0., 16.1]),
            ..initial
        }
        .propagates_change(initial)
    );
    assert!(!FLumenGlobalLightingState::default().propagates_change(Default::default()));
}

/// Route a quality override through the page allocator and compression capability selection.
fn check_surface_settings(mesh: &FLumenMeshCards, origin: [f64; 3]) -> Result<(), String> {
    let config = ue_core::config::FConfigFile::parse(
        br"[Quality]
r.LumenScene.SurfaceCache.AtlasSize=2048
r.LumenScene.SurfaceCache.CardMaxResolution=256
r.LumenScene.SurfaceCache.CardCapturesPerFrame=1
r.LumenScene.SurfaceCache.CardCaptureRefreshFraction=0
r.LumenScene.SurfaceCache.Compress=2
r.LumenScene.SurfaceCache.AllowCardDownsampleFromSelf=0
r.LumenScene.SurfaceCache.Feedback.TileSize=7
r.LumenScene.SurfaceCache.Feedback.UniqueElements=100
r.LumenScene.SurfaceCache.Feedback.MinPageHits=12.5
r.LumenScene.SurfaceCache.Feedback.ResLevelBias=-0.25
r.LumenScene.Radiosity.ProbeOcclusion=1
r.LumenScene.Radiosity.ProbeOcclusionStrength=0.625
r.LumenScene.Radiosity.Temporal.FixedJitterIndex=-1
r.LumenScene.Radiosity.SpatialFilterProbes=1
r.LumenScene.Radiosity.SpatialFilterProbes.KernelSize=2
r.DistanceFields.MaxObjectBoundingRadius=64000
r.DistanceFields.SurfaceBiasExpand=0.375
r.ViewDistanceScale=0.75
r.ViewDistanceScale.ApplySecondaryScale=1
r.ViewDistanceScale.SecondaryScale=2
r.RayTracing.Geometry.Text=0
r.RayTracing.Geometry.StaticMeshes.WPO.CullingRadius=2000
r.RayTracing.Geometry.InstancedStaticMeshes.EvaluateWPO=-1
r.RayTracing.Geometry.NaniteProxies.WPO=0
r.Lumen.HardwareRayTracing.AvoidSelfIntersections=2
r.Lumen.HardwareRayTracing.MaxIterations=12288
r.Lumen.HardwareRayTracing.MeshSectionVisibilityTest=0
r.LumenScene.DirectLighting.HardwareRayTracing.ForceTwoSided=1
r.LumenScene.DirectLighting.HardwareRayTracing.ShadowRayBias=0.625
r.LumenScene.DirectLighting.HardwareRayTracing.EndBias=1.75
r.Lumen.ScreenProbeGather.RadianceCache.ClipmapWorldExtent=3000
r.Lumen.ScreenProbeGather.RadianceCache.ReprojectionRadiusScale=2
r.Lumen.RadianceCache.ForceFullUpdate=1
r.Lumen.RadianceCache.TemporaryAtlasDownsampleFactor=8
r.Lumen.RadianceCache.DownsampleDistanceFromCamera=3250
r.Lumen.RadianceCache.ForceUniformTraceTileLevel=0
r.Lumen.HardwareRayTracing.SkipBackFaceHitDistance=2.5
r.Lumen.HardwareRayTracing.SkipTwoSidedHitDistance=0.375
r.Lumen.HardwareRayTracing.MinTraceDistanceToSampleSurfaceCache=15
r.Lumen.ScreenProbeGather.HardwareRayTracing.Bias=0.25
r.Lumen.ScreenProbeGather.HardwareRayTracing.NormalBias=0.75
r.Lumen.HardwareRayTracing.PullbackBias=6
r.Lumen.HardwareRayTracing.SurfaceCacheSampling.DepthBias=7.5
[ConsoleVariables]
r.Lumen.Reflections.DistantScreenTraces=2
r.Lumen.Reflections.DistantScreenTraces.DepthThreshold=1.75
r.Lumen.Reflections.DistantScreenTraces.MaxTraceDistance=163840
r.Lumen.Reflections.DistantScreenTraces.StepOffsetBias=-0.25
",
    )
    .map_err(|e| format!("Parse surface quality settings: {e}"))?;
    let reflections = ue_engine::FPostProcessSettings::from_config(&config)
        .map_err(|e| format!("Read distant screen tracing controls: {e}"))?
        .lumen_reflections;
    assert_eq!(reflections.distant_screen_traces, 2);
    assert_eq!(reflections.distant_depth_threshold, 1.75);
    assert_eq!(reflections.distant_max_trace_distance, 163840.);
    assert_eq!(reflections.distant_step_offset_bias, -0.25);
    let mut quality = ue_engine::scalability::FQualityLevels::default();
    assert_eq!(quality.uniform_trace_tile_level(), 1);
    let history =
        rhi::FRHIRadianceCacheHistory::reproject([-1., 0., 5000.], [105., -105., 0.], 2500., false);
    assert_eq!(
        history.clipmap_shift,
        [[-2, 2, 48], [-1, 1, 24], [-1, 1, 12], [-1, 1, 6]]
    );
    assert_eq!(
        history.packed_shifts(),
        [0xfffffffe, 0x01010102, 0x060c1830]
    );
    quality
        .apply_section(&config, "Quality")
        .map_err(|e| format!("Read surface profile: {e}"))?;
    assert!(quality.radiance_cache_force_full_update);
    let objects = quality
        .surface_cache
        .scene_view
        .global_distance_field
        .object_settings();
    assert!(objects.includes_bounds(2, 100000.));
    assert!(!objects.includes_bounds(1, 64000.));
    assert_eq!(objects.surface_bias_expand(), 0.375);
    assert_eq!(objects.view_distance_scale(), 1.5);
    assert_eq!(quality.temporary_atlas_downsample_factor, 8);
    assert_eq!(quality.radiance_cache_downsample_distance(), 3250.);
    assert_eq!(quality.uniform_trace_tile_level(), 0);
    assert_eq!(quality.clipmap_world_extent(), 3000.);
    assert_eq!(quality.reprojection_radius_scale(), 2.);
    let grid = rhi::FRHIRadianceCacheHistory::translated_clipmaps(
        [125., -1., 0.],
        quality.clipmap_world_extent(),
    );
    assert_eq!(grid[0], [-3062.5, -3186.5, -3062.5, 125.]);
    let mut probes = rhi::FRHIRadianceCacheParameters::default();
    assert_eq!(
        probes.temporary_atlas_size_in_probes(150, false, false),
        [64, 43]
    );
    assert_eq!(
        probes.temporary_atlas_size_in_probes(150, true, false),
        [128; 2]
    );
    assert_eq!(
        probes.temporary_atlas_size_in_probes(150, false, true),
        [128; 2]
    );
    probes.force_full_update = true;
    assert_eq!(
        probes.temporary_atlas_size_in_probes(150, false, false),
        [128; 2]
    );
    let trace = renderer::lumen_hardware_ray_tracing_materials::traversal_settings(
        quality.hardware_ray_tracing,
    );
    assert_eq!(
        trace
            .traversal_word(false)
            .map_err(|e| format!("Encode any-hit mode: {e}"))?,
        0xa0003000
    );
    assert!(!quality.hardware_ray_tracing.text_meshes);
    check_wpo_policy(quality.hardware_ray_tracing);
    assert!(!trace.mesh_section_visibility_test);
    assert!(trace.force_two_sided_shadows);
    assert_eq!(trace.direct_shadow_bias, [0.625, 1.75]);
    assert_eq!(trace.skip_distances, [2.5, 0.375]);
    assert_eq!(trace.screen_probe_bias, [0.25, 0.75, 6.]);
    assert_eq!(trace.min_sample_distance, 15.);
    assert_eq!(trace.surface_cache_depth_bias, 7.5);
    let automatic = rhi::FRHILumenRayTracingSettings::default();
    assert_eq!(
        automatic
            .traversal_word(false)
            .map_err(|e| format!("Encode retrace: {e}"))?,
        0x40002000
    );
    assert_eq!(
        automatic
            .traversal_word(true)
            .map_err(|e| format!("Encode callbacks: {e}"))?,
        0x80002000
    );
    let task =
        renderer::lumen_scene_rendering::FLumenSurfaceCacheUpdateMeshCardsTask::from_settings(
            30000.,
            1.,
            1.,
            false,
            quality.surface_cache,
        );
    assert_eq!(task.captures_per_frame(), 1);
    let settings = quality.surface_cache;
    assert!(!settings.allow_downsample_from_self);
    assert_eq!(settings.feedback.tile_size(), 8);
    assert_eq!(settings.feedback.unique_elements(), 128);
    assert_eq!(settings.feedback.min_page_hits(), 12.5);
    assert_eq!(settings.feedback.res_level_bias(), -0.25);
    assert_eq!(settings.lighting.filter_kernel(), 2);
    assert_eq!(settings.lighting.fixed_jitter_index, -1);
    assert_eq!(settings.lighting.probe_occlusion_strength(), 0.625);
    let mut next = settings;
    next.lighting.max_frames_accumulated = 8;
    next.capture_factor = 16;
    assert!(settings.retains_pages(next));
    next.allow_downsample_from_self = true;
    assert!(!settings.retains_pages(next));
    let meshes = std::slice::from_ref(mesh);
    let mut cache = FLumenCardRenderer::capture_with_task(meshes, &[origin], &task, 1.)
        .map_err(|e| format!("Create reduced surface cache: {e}"))?;
    assert_eq!(cache.lighting_frame_index(), 2);
    assert_eq!(cache.atlas_size, [2048; 2]);
    assert_eq!(cache.capture_size, [256; 2]);
    assert_eq!(cache.pages.len(), 1);
    cache
        .advance(meshes)
        .map_err(|e| format!("Capture second face: {e}"))?;
    assert_eq!(cache.resident_pages(), 2);
    cache
        .advance(meshes)
        .map_err(|e| format!("Check disabled refresh: {e}"))?;
    assert!(cache.pages.is_empty());
    let lighting_frame = cache.lighting_frame_index();
    assert_eq!(lighting_frame, 4);
    let mut frozen = task;
    frozen.settings.freeze = true;
    assert_eq!(frozen.tile_capture_limit(), 0);
    let retained = cache.resident_pages();
    cache
        .advance_view(meshes, &[origin], &frozen)
        .map_err(|e| format!("Freeze surface residency: {e}"))?;
    assert_eq!(cache.lighting_frame_index(), lighting_frame);
    assert_eq!(cache.resident_pages(), retained);
    assert!(cache.pages.is_empty());
    frozen.settings.freeze = false;
    frozen.settings.freeze_update_frame = true;
    assert!(frozen.settings.update_frame_frozen());
    assert_eq!(frozen.tile_capture_limit(), 1);
    cache
        .advance_view(meshes, &[origin], &frozen)
        .map_err(|e| format!("Resume capture with fixed clock: {e}"))?;
    assert_eq!(cache.lighting_frame_index(), lighting_frame);
    assert_eq!(cache.resident_pages(), retained);
    use rhi::ESurfaceCacheCompression;
    let mode = ESurfaceCacheCompression::from_setting(quality.surface_cache.compress);
    assert_eq!(
        mode.supported(false, true),
        ESurfaceCacheCompression::Disabled
    );
    assert_eq!(
        ESurfaceCacheCompression::default().supported(true, true),
        ESurfaceCacheCompression::UAVAliasing
    );
    assert_eq!(
        mode.supported(true, false),
        ESurfaceCacheCompression::CopyTextureRegion
    );
    assert_eq!(
        ESurfaceCacheCompression::default().supported(true, false),
        ESurfaceCacheCompression::Disabled
    );
    Ok(())
}

/// Check receiver and virtual-hit reprojection with a translated, off-center camera.
fn check_clip_history() {
    let rect = ue_core::FIntRect::new(8, 205, 1518, 813);
    let mut view = ue_engine::FSceneView::orbit(rect, 0., 0., 1.);
    view.origin = [0.; 3];
    view.near_clip_plane = 10.;
    let previous = view.history_projection();
    view.origin = [30., 20., -5.];
    let matrix = view
        .history_projection()
        .clip_to_prev_clip(&previous, [0.; 3]);
    let packed = rhi::FRHIClipToPrevClip::from_matrix(matrix, [11., 22., 33.]).for_frame(true, 17);
    assert_eq!(packed.rows[3][3].to_bits(), 17);
    assert!(packed.is_valid());
    assert_eq!(packed.rows[0][3], 11.);
    let cut = packed.for_frame(false, 18);
    assert!(!cut.is_valid());
    assert_eq!(cut.rows[3][3].to_bits(), 18);
    let [sx, sy] = view.projection_scale().map(|v| v as f32);
    for depth in [100., 500., 1000.] {
        let center = 1. - 2. * (view.center[1] - rect.min.y as f32) / rect.height() as f32;
        let input = [0., center, view.near_clip_plane / depth, 1.];
        let project = |column: usize| -> f32 {
            input
                .iter()
                .zip(packed.rows)
                .map(|(v, row)| v * row[column])
                .sum()
        };
        let w = project(2);
        assert!((project(0) / w - 30. * sx / (depth + 20.)).abs() < 1e-6);
        assert!((project(1) / w - center + 5. * sy / (depth + 20.)).abs() < 1e-6);
        assert!((input[2] / w - 10. / (depth + 20.)).abs() < 1e-6);
    }
    let rebased = view
        .history_projection()
        .clip_to_prev_clip(&previous, view.origin.map(f64::from));
    for (i, row) in rebased.iter().enumerate() {
        for (j, value) in row.iter().enumerate() {
            let expected = if i == j { 1. } else { 0. };
            assert!((value - expected).abs() < 1e-6);
        }
    }
}

/// Check component opt-in, proxy overrides and the transition back to rigid geometry.
fn check_wpo_policy(mut settings: ue_engine::scalability::FLumenHardwareRayTracingSettings) {
    use ue_engine::ray_tracing_wpo::{FRayTracingWPOInputs, resolve_ray_tracing_wpo_config};
    let mut input = FRayTracingWPOInputs {
        materials_use_world_position_offset: true,
        evaluate_world_position_offset: true,
        instanced: true,
        ..Default::default()
    };
    let rigid = resolve_ray_tracing_wpo_config(input, settings);
    assert!(rigid.has_ray_tracing_representation && !rigid.dynamic_ray_tracing_geometry);
    input.evaluate_world_position_offset_in_ray_tracing = true;
    let animated = resolve_ray_tracing_wpo_config(input, settings);
    let bounds =
        ue_core::box_sphere_bounds::FBoxSphereBounds::from_points(&[[-1., 0., 0.], [1., 0., 0.]]);
    assert!(animated.evaluate_in_view([2001., 0., 0.], &bounds, settings));
    assert!(!animated.evaluate_in_view([2002., 0., 0.], &bounds, settings));
    input.nanite_proxy_mesh = true;
    assert!(!resolve_ray_tracing_wpo_config(input, settings).dynamic_ray_tracing_geometry);
    settings.instances_evaluate_wpo = 1;
    input.supports_per_instance_dynamic_geometry = false;
    assert!(resolve_ray_tracing_wpo_config(input, settings).per_instance_dynamic_geometry_refused);
    settings.static_meshes_wpo = 0;
    let hidden = resolve_ray_tracing_wpo_config(input, settings);
    assert!(
        !hidden.has_ray_tracing_representation && !hidden.per_instance_dynamic_geometry_refused
    );
}

/// Preserve material remaps when two TLAS transforms share one indexed static mesh.
fn check_indexed_instances() -> Result<(), String> {
    use rhi::{
        FRayTracingGeometryInstance, FRayTracingGeometrySource, FRayTracingSceneBuildParams,
    };
    let positions = [[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [1., 1., 0.]];
    let indices = [0, 1, 2, 2, 1, 3];
    let instance = |first_face, x| FRayTracingGeometryInstance {
        first_face,
        positions: &positions,
        indices: &indices,
        transform: [[1., 0., 0., x], [0., 1., 0., 0.], [0., 0., 1., 0.]],
    };
    let mut data = render_core::FShaderParameters::default();
    data.push([0.; 3], 0.);
    data.push([1.; 3], 4.);
    for owner in [0u32, 1, 0, 1] {
        for _ in 0..4 {
            data.push([0.; 3], 0.);
        }
        data.push([0., 0., f32::from_bits(owner)], 0.);
    }
    let base = rhi::FRayTracingSceneInstanceId::new(12)
        .map_err(|e| format!("Create geometry base: {e}"))?;
    let make = |face_order| rhi::FRHIRayTracingGeometry {
        dynamic: None,
        scene_base: base,
        source: &data,
        user_data: 4,
        stride: 5,
        local: Some(FRayTracingGeometrySource {
            standalone: false,
            instances: [instance(0, 3.), instance(2, -7.)].into(),
            face_order,
        }),
        instance_masks: [rhi::FRayTracingInstanceMaskAndFlags::new(true, true, true, true); 2]
            .into(),
    };
    let scene = FRayTracingSceneBuildParams::collect(&[make(&[1, 2, 0, 3])])
        .map_err(|e| format!("Collect shared indexed geometry: {e}"))?;
    assert!(scene.vertices.is_empty());
    assert_eq!(scene.positions, positions);
    assert!(scene.indices.is_empty());
    assert_eq!(scene.indices16, [0, 1, 2, 2, 1, 3]);
    assert_eq!(scene.segments[0].stream, scene.segments[1].stream);
    let offsets: Vec<_> = scene.instances().map(|(_, m)| m.transform[0][3]).collect();
    assert_eq!(
        scene
            .instances()
            .map(|(_, m)| m.id.raw())
            .collect::<Vec<_>>(),
        [12, 13]
    );
    assert_eq!(offsets, [3., -7.]);
    let translated: Vec<_> = scene
        .instances()
        .map(|(_, instance)| {
            let matrix = instance.local_to_translated_world([-4., 13., -1.]);
            for (axis, row) in matrix.iter().enumerate() {
                assert_eq!(&row[..3], &instance.transform[axis].map(|v| v as f32)[..3]);
            }
            matrix[0][3]
        })
        .collect();
    assert_eq!(translated, [-1., -11.]);
    let mut distant = scene
        .instances()
        .next()
        .ok_or("Missing instance for precision check")?
        .1;
    distant.transform[0][3] = 268435456.125;
    assert_eq!(
        distant.local_to_translated_world([-268435456., 0., 0.])[0][3],
        0.125
    );
    assert_eq!(
        scene
            .instances()
            .map(|(_, m)| m.transform[0][3])
            .collect::<Vec<_>>(),
        offsets
    );
    let lut = scene
        .shader_table()
        .map_err(|e| format!("Collect shared mesh hits: {e}"))?;
    let rows = lut.rows();
    assert_eq!(rows[0], [4, 2]);
    assert_eq!(rows[2], [6, 2]);
    assert_eq!(rows[1], [lut.positions, lut.indices16 * 4 + 1]);
    assert_eq!(rows[3], rows[1]);
    assert_eq!(rows[4..8], [[4, 12], [4, 2], [4, 7], [4, 17]]);
    assert_eq!(
        &lut.words[lut.indices16 as usize..][..3],
        &[1 << 16, 2 | (2 << 16), 1 | (3 << 16)]
    );
    let mut mixed = make(&[1, 2, 0, 3]);
    std::sync::Arc::make_mut(&mut mixed.instance_masks)[1].dynamic_geometry = true;
    mixed.dynamic = Some([[[0.; 3]; 3], [[1.; 3]; 3], [[2.; 3]; 3], [[3.; 3]; 3]].into());
    let moved = FRayTracingSceneBuildParams::collect(&[mixed])
        .map_err(|e| format!("Collect rigid and dynamic instances: {e}"))?;
    assert_eq!(moved.vertices, [[[1.; 3]; 3], [[3.; 3]; 3]]);
    assert_eq!(moved.indices16, scene.indices16);
    assert_eq!(
        moved
            .instances()
            .map(|(_, m)| m.transform[0][3])
            .collect::<Vec<_>>(),
        [3., 0.]
    );
    let mut glyphs = render_core::FShaderParameters::default();
    glyphs.push([0.; 3], 0.);
    glyphs.push([1.; 3], 2.);
    for _ in 0..2 {
        for _ in 0..4 {
            glyphs.push([0.; 3], 0.);
        }
        glyphs.push([0., 0., f32::from_bits(u32::MAX)], 0.);
    }
    let page = rhi::FRHIRayTracingGeometry {
        source: &glyphs,
        scene_base: rhi::FRayTracingSceneInstanceId::INVALID,
        local: Some(FRayTracingGeometrySource {
            standalone: true,
            instances: [instance(10, 7.)].into(),
            face_order: &[11, 10],
        }),
        instance_masks: [rhi::FRayTracingInstanceMaskAndFlags::new(
            true, true, true, true,
        )]
        .into(),
        user_data: 1 << 28,
        stride: 5,
        dynamic: None,
    };
    let text = FRayTracingSceneBuildParams::collect(&[page])
        .map_err(|e| format!("Trace standalone font page: {e}"))?;
    assert_eq!(text.segments[0].mask, 0x31);
    assert_eq!(text.positions, positions);
    assert_eq!(text.indices16, indices.map(|i| i as u16));
    assert!(text.instances().any(|(_, instance)| instance.id
        == rhi::FRayTracingSceneInstanceId::INVALID
        && instance.transform[0][3] == 7.));
    let mut overflow = make(&[1, 2, 0, 3]);
    overflow.scene_base = rhi::FRayTracingSceneInstanceId::new(0x00ff_fffe)
        .map_err(|e| format!("Reserve last valid TLAS entry: {e}"))?;
    assert!(FRayTracingSceneBuildParams::collect(&[overflow]).is_err());
    assert!(FRayTracingSceneBuildParams::collect(&[make(&[1, 2, 1, 3])]).is_err());
    assert!(FRayTracingSceneBuildParams::collect(&[make(&[2, 1, 0, 3])]).is_err());
    Ok(())
}

/// Verify interleaved owners, hidden faces, material visibility and local hardware indices.
fn check_instance_ranges() -> Result<(), String> {
    use rhi::{FRayTracingInstanceMaskAndFlags as Mask, FRayTracingSceneBuildParams};
    let mut data = render_core::FShaderParameters::default();
    data.push([0.; 3], 0.);
    data.push([1.; 3], 4.);
    for (index, owner) in [1u32, 0, 1, 2].into_iter().enumerate() {
        data.push([index as f32, 0., 0.], 0.);
        data.push([1., 0., 0.], 0.);
        data.push([0., 1., 0.], 0.);
        data.push([0.; 3], 0.);
        data.push([0., 0., f32::from_bits(owner)], 0.);
    }
    let mut double = Mask::new(true, true, true, true);
    double.disable_triangle_culling = true;
    let base = rhi::FRayTracingSceneInstanceId::new(30)
        .map_err(|e| format!("Create interleaved base: {e}"))?;
    let source = rhi::FRHIRayTracingGeometry {
        dynamic: None,
        scene_base: base,
        local: None,
        source: &data,
        user_data: 1 << 29,
        instance_masks: [
            Mask::new(false, false, true, false),
            double,
            Mask::default(),
        ]
        .into(),
        stride: 5,
    };
    let shared = std::sync::Arc::clone(&source.instance_masks);
    let result = FRayTracingSceneBuildParams::collect(&[source])
        .map_err(|e| format!("Gather interleaved instances: {e}"))?;
    assert_eq!(
        result
            .instances()
            .map(|(_, m)| m.id.raw())
            .collect::<Vec<_>>(),
        [31, 30]
    );
    assert_eq!(result.segments.len(), 2);
    assert_eq!(result.segments[0].mask, 0x35);
    assert!(result.segments[0].disable_triangle_culling);
    assert_eq!(result.segments[1].mask, 0x10);
    assert_eq!(result.vertices[1][1], [3., 0., 0.]);
    let rows = result
        .shader_table()
        .map_err(|e| format!("Read local triangle offsets: {e}"))?;
    let rows = rows.rows();
    assert_eq!(rows[0], [4, 2]);
    assert_eq!(rows[2], [6, 1]);
    assert_eq!(rows[1][1], u32::MAX);
    assert_eq!(rows[4..7], [[1 << 29, 2], [1 << 29, 12], [0, 7]]);
    let section = |user_data, instance_masks| rhi::FRHIRayTracingGeometry {
        dynamic: None,
        scene_base: base,
        local: None,
        source: &data,
        user_data,
        instance_masks,
        stride: 5,
    };
    let separate = std::sync::Arc::from(shared.as_ref());
    let combined = FRayTracingSceneBuildParams::collect(&[
        section(1 << 29, std::sync::Arc::clone(&shared)),
        section(1 | (1 << 28), shared),
        section(2, separate),
    ])
    .map_err(|e| format!("Collect mixed material instances: {e}"))?;
    let sizes: Vec<_> = combined.geometries().map(<[_]>::len).collect();
    assert_eq!(sizes, [2, 2, 1, 1]);
    let table = combined
        .shader_table()
        .map_err(|e| format!("Map mixed geometry hits: {e}"))?;
    let table = table.rows();
    let headers: Vec<_> = table[..12].iter().step_by(2).copied().collect();
    assert_eq!(
        headers,
        [[12, 2], [15, 2], [14, 1], [17, 1], [18, 2], [20, 1]]
    );
    assert_eq!(table[headers[1][0] as usize + 1], [1 | (1 << 28), 12]);
    assert_eq!(table[headers[3][0] as usize], [1 | (1 << 28), 7]);
    Ok(())
}

/// Check legacy records, asymmetric component bounds and derived mesh box precision.
fn check_render_bounds() -> Result<(), String> {
    use ue_core::box_sphere_bounds::{FBoxSphereBounds, FBoxSphereBoundsBuilder};
    let bytes = [30f32, 0., 0., 10., 2., 3., 11.]
        .into_iter()
        .flat_map(f32::to_le_bytes)
        .collect::<Vec<_>>();
    let first = FBoxSphereBounds::from_property(&bytes)
        .map_err(|e| format!("Decode legacy render bounds: {e}"))?;
    let large = [50f64, 0., 0., 5., 2., 3., 6.]
        .into_iter()
        .flat_map(f64::to_le_bytes)
        .collect::<Vec<_>>();
    let second = FBoxSphereBounds::from_property(&large)
        .map_err(|e| format!("Decode large-world bounds: {e}"))?;
    let mut builder = FBoxSphereBoundsBuilder::default();
    builder.append(first);
    builder.append(second);
    let bounds = builder.finish().ok_or("Missing combined LOD bounds")?;
    assert_eq!(bounds.mesh_data_box(), [[20., -2., -3.], [55., 2., 3.]]);
    let component = bounds
        .extended([1., 0., 0.], [3., 0., 0.])
        .map_err(|e| format!("Apply extension: {e}"))?;
    assert_eq!(component.mesh_data_box(), [[19., -2., -3.], [58., 2., 3.]]);
    assert!(FBoxSphereBounds::from_property(&bytes[..27]).is_err());
    let local = FBoxSphereBounds {
        origin: [0.; 3],
        box_extent: [1., 2., 2.],
        sphere_radius: 2.,
    };
    let mut group = FBoxSphereBoundsBuilder::default();
    let mut pose = FTransform::identity();
    pose.translation = [-4., 0., 0.];
    group.append_transformed_box(local, pose);
    pose.translation = [4., 0., 0.];
    pose.scale = [-1., 1., 1.];
    group.append_transformed_box(local, pose);
    let world = group.finish().ok_or("Missing instance bounds")?.scaled(2.);
    assert_eq!(world.origin, [0.; 3]);
    assert_eq!(world.box_extent, [10., 4., 4.]);
    assert_eq!(world.sphere_radius, 2. * 33f64.sqrt());
    use ue_engine::static_material::{FMeshMaterialKey, FMeshSectionInfo, FMeshSectionInfoMap};
    let mut sections = FMeshSectionInfoMap::default();
    sections.set(
        FMeshMaterialKey::new(0, 3),
        FMeshSectionInfo {
            cast_shadow: false,
            material_index: 5,
            ..Default::default()
        },
    );
    let inherited = sections.get(FMeshMaterialKey::new(1, 3));
    assert!(!inherited.cast_shadow);
    assert_eq!(inherited.material_index, 5);
    assert_eq!(sections.get(FMeshMaterialKey::new(1, 4)).material_index, 4);
    let policy = render_core::vertex::FRayTracingGeometrySegmentFlags::new(
        true,
        inherited.cast_shadow,
        true,
    );
    let visible = rhi::FRayTracingInstanceMaskAndFlags::new(true, true, true, true);
    assert_eq!(visible.section(policy, 1 << 29), 0x31);
    assert!(policy.force_opaque());
    let mut mesh = ue_engine::mesh::FMeshDescription {
        positions: vec![[0.; 3], [2., 0., 0.], [0., 1., 0.], [500.; 3]],
        triangles: vec![[0, 0, 1], [0, 1, 2]],
        polygon_groups: vec![0, 1],
        normals: vec![[[0., 0., 1.]; 3]; 2],
        tangents: vec![[[1., 0., 0., 1.]; 3]; 2],
        ..Default::default()
    };
    let build = ue_engine::engine_types::FMeshBuildSettings {
        build_scale: [-2., 3., 1.],
        ..Default::default()
    };
    let bounds = build
        .vertex_builder()
        .build_vertex_buffer(&mut mesh, true)
        .map_err(|e| format!("Apply reflected mesh scale: {e}"))?
        .ok_or("No surviving mesh bounds")?;
    assert_eq!(bounds.mesh_data_box(), [[-4., 0., 0.], [0., 3., 0.]]);
    assert_eq!(mesh.polygon_groups, [1]);
    assert_eq!(mesh.tangents[0][0], [-1., 0., 0., -1.]);
    Ok(())
}

/// Project a mirrored, two-sided plane through card fitting, locked capture and mip fallback.
pub fn run() -> Result<(), String> {
    check_instance_ranges().map_err(|e| format!("Verify DXR instance rows: {e}"))?;
    check_indexed_instances().map_err(|e| format!("Verify indexed DXR instances: {e}"))?;
    check_render_bounds().map_err(|e| format!("Verify derived bounds: {e}"))?;
    check_clip_history();
    check_hit_group_bindings().map_err(|e| format!("Validate ray tracing hit groups: {e}"))?;
    propagate_global_lighting_changes();
    check_clipmap_camera();
    check_card_span_and_ahs().map_err(|e| format!("Verify card spans and AHS: {e}"))?;
    let [a, b, c, d] = [
        [-20., -20., 0.],
        [20., -20., 0.],
        [20., 20., 0.],
        [-20., 20., 0.],
    ];
    let params = FClusteringParams {
        max_lumen_mesh_cards: 12,
        min_density: 0.2,
        normal_threshold: 0.25,
    };
    let representation = params
        .build_mesh_cards(&[[a, b, c], [a, c, d]], &[true; 2])
        .map_err(|e| format!("Fit plane: {e}"))?;
    let field = mesh_utilities::FDistanceFieldBuildSettings::default();
    let expanded = params
        .build_with_distance_field(&[[a, b, c], [a, c, d]], &[true; 2], Some(field))
        .map_err(|e| format!("Fit distance field plane: {e}"))?;
    let bounds = expanded.mesh_cards_build_data.bounds;
    let x = 20. + 40. / 7. + 1.;
    let z = 1. + 2. / 7. + 1.;
    assert_eq!(bounds, [[-x, -x, -z], [x, x, z]]);
    let authored = params
        .build_with_render_bounds(
            &[[a, b, c], [a, c, d]],
            &[true; 2],
            None,
            [[-24., -20., -2.], [22., 20., 3.]],
        )
        .map_err(|e| format!("Fit plane inside multiple source LODs: {e}"))?;
    assert_eq!(
        authored.mesh_cards_build_data.bounds,
        [[-25., -21., -3.], [23., 21., 4.]]
    );
    let excluded = params
        .build_with_sections(
            &[[a, b, c], [a, c, d]],
            &[true; 2],
            &[false; 2],
            None,
            [a, c],
        )
        .map_err(|e| format!("Filter disabled distance field sections: {e}"))?;
    assert!(excluded.mesh_cards_build_data.card_build_data.is_empty());
    let disabled = mesh_utilities::FDistanceFieldBuildSettings {
        resolution_scale: 0.,
        ..field
    };
    assert!(
        disabled
            .build_bounds([a, c], true)
            .map_err(|e| format!("Check disabled distance field: {e}"))?
            .is_none()
    );
    let mut transform = FTransform::identity();
    transform.scale = [-2., 1., 1.];
    transform.translation = [123456789.25, 0., 0.];
    let group = renderer::lumen_scene::FLumenPrimitiveGroupCullingInfo::from_instance(
        ue_core::box_sphere_bounds::FBoxSphereBounds::from_points(&[a, b, c, d]),
        1.,
        transform,
        false,
    )
    .ok_or("Mirrored source was culled")?;
    let task = renderer::lumen_scene_rendering::FLumenSurfaceCacheUpdateMeshCardsTask::new(
        30000., 1., 1., false,
    );
    let mut cluster = group;
    let mut sibling = FTransform::identity();
    sibling.scale = [0.001; 3];
    let source = ue_core::box_sphere_bounds::FBoxSphereBounds::from_points(&[a, b, c, d]);
    use renderer::lumen_scene::FLumenPrimitiveGroupCullingInfo as CullingInfo;
    assert!(!CullingInfo::track_primitive_instance(
        source, sibling, false
    ));
    assert!(!task.instance_range_visible(&cluster, &[[0.; 3]]));
    cluster.include_instance(&CullingInfo::instance_bounds(source, 1., sibling, false));
    assert!(task.instance_range_visible(&cluster, &[[0.; 3]]));
    assert_eq!(
        task.primitive_distance_squared(&group, &[transform.translation], false),
        Some(0.)
    );
    assert!(
        task.primitive_distance_squared(&group, &[[0.; 3]], false)
            .is_none()
    );
    let mut mesh =
        FLumenMeshCards::initialize(&representation.mesh_cards_build_data, transform, false)
            .ok_or("Plane cards rejected")?;
    if mesh.cards.len() != 2
        || mesh.candidate_mask(transform.translation, [0., 0., 1.], 0.) != 2
        || mesh.card_lookup[4] != 1
    {
        return Err(format!("Unexpected plane lookup {:?}", mesh.card_lookup));
    }
    let origins: Vec<_> = mesh.cards.iter().map(|card| card.world_origin).collect();
    let mut shifted = transform;
    shifted.translation[0] += 256.;
    shifted.scale[0] = -shifted.scale[0];
    assert!(mesh.set_transform(shifted));
    assert_eq!(mesh.local_position(shifted.translation), [0.; 3]);
    assert!(
        mesh.cards
            .iter()
            .zip(&origins)
            .all(|(card, origin)| card.world_origin != *origin)
    );
    let mut degenerate = shifted;
    degenerate.scale[0] = 0.;
    assert!(!mesh.set_transform(degenerate));
    assert_eq!(mesh.local_position(shifted.translation), [0.; 3]);
    assert!(mesh.set_transform(transform));
    assert!(mesh.cards.iter().map(|card| card.world_origin).eq(origins));
    check_surface_settings(&mesh, transform.translation)
        .map_err(|e| format!("Configure surface capture: {e}"))?;
    let mut plan = FLumenCardRenderer::first_capture(
        std::slice::from_ref(&mesh),
        &[transform.translation],
        30000.,
        1.,
        1.,
    )
    .map_err(|e| format!("Capture plane: {e}"))?;
    if plan.pages.len() != 2 || plan.capture_texels != 128 || plan.atlas.free_pages() != 1023 {
        return Err(format!(
            "Unexpected plane allocations {} / {}",
            plan.pages.len(),
            plan.capture_texels
        ));
    }
    for page in &plan.pages {
        let center = page.project(transform.translation);
        let [[left, top], [right, bottom]] = page.capture_rect;
        let pixel = [
            (left + right) as f32 * 0.5,
            (top + bottom) as f32 * 0.5,
            center[2] as f32,
            1.,
        ];
        let inverse = page.sv_position_to_translated_world();
        for (axis, world) in transform.translation.iter().enumerate() {
            let delta = pixel
                .iter()
                .zip(inverse)
                .map(|(v, row)| v * row[axis])
                .sum::<f32>();
            if (page.view_origin[axis] + f64::from(delta) - world).abs() > 1e-4 {
                return Err(format!(
                    "Card center did not survive the viewport inverse on axis {axis}"
                ));
            }
        }
        if center[0].abs() > 1e-6 || center[1].abs() > 1e-6 || (center[2] - 0.5).abs() > 1e-6 {
            return Err(format!("Wrong card projection {center:?}"));
        }
    }
    let view = ue_engine::FSceneView::orbit(ue_core::FIntRect::new(0, 0, 64, 64), 0., 0., 1.);
    check_trace_visibility(&view);
    for (spacing, expected) in [(4, 8), (2, 2)] {
        let params = rhi::FRHIRadiosityParameters {
            probe_spacing: spacing,
            hemisphere_resolution: 4,
            max_trace_distance: 20000.,
            temporal: true,
            max_frames: 4,
            jitter_index: -1,
            filter_kernel: 2,
            ..Default::default()
        };
        assert_eq!(params.temporal_period(false), 1);
        let mut changed = params;
        changed.enabled = true;
        check_radiosity_graph(changed).map_err(|e| format!("Validate probe graph: {e}"))?;
        let mut inspection = changed;
        inspection.capture_hit_distance = true;
        assert!(inspection.needs_hit_distance());
        assert_eq!(inspection.probe_occlusion_word(), 1 << 31);
        assert!(!inspection.compatible_atlas(changed));
        check_radiosity_graph(inspection)
            .map_err(|e| format!("Validate inspected probe graph: {e}"))?;
        changed.probe_occlusion_strength = 0.25;
        assert_eq!(
            changed.probe_occlusion_word() & 0x7fff_ffff,
            0.25f32.to_bits()
        );
        check_radiosity_graph(changed)
            .map_err(|e| format!("Validate occluded probe graph: {e}"))?;
        let mut history = rhi::FRHIRadiosityHistory::default();
        assert!(history.indirect_lighting_valid(params));
        assert!(!history.indirect_lighting_valid(changed));
        history.finish_frame(changed, false, true);
        assert!(!history.indirect_lighting_valid(changed));
        history.finish_frame(changed, true, false);
        assert!(!history.indirect_lighting_valid(changed));
        history.finish_frame(changed, true, true);
        assert!(history.indirect_lighting_valid(changed));
        let mut unoccluded = changed;
        unoccluded.probe_occlusion_strength = 0.;
        assert!(history.indirect_lighting_valid(unoccluded));
        history.finish_frame(unoccluded, true, true);
        assert!(!history.indirect_lighting_valid(changed));
        history.finish_frame(changed, true, true);
        assert!(!params.compatible_atlas(changed));
        let mut tuning = changed;
        tuning.probe_occlusion_strength = 0.75;
        tuning.temporal = false;
        assert!(changed.compatible_atlas(tuning));
        assert!(history.indirect_lighting_valid(tuning));
        tuning.hemisphere_resolution *= 2;
        assert!(!changed.compatible_atlas(tuning));
        assert!(!history.indirect_lighting_valid(tuning));
        history.finish_frame(params, true, true);
        assert!(!history.indirect_lighting_valid(changed));
        assert_eq!(params.temporal_period(true), 4);
        assert_eq!(params.filter_constants(true), [38, u32::MAX]);
        let layout = params
            .layout([128, 256])
            .map_err(|e| format!("Plan probe atlas: {e}"))?;
        let active = layout
            .dispatch_capacity(2)
            .map_err(|e| format!("Size tile queue: {e}"))?;
        let word = params
            .sampling_word(2)
            .map_err(|e| format!("Encode tile schedule: {e}"))?;
        if active != expected
            || layout.history != [16, 32]
            || layout.rays != [512 / spacing, 1024 / spacing]
            || 1 << (word & 3) != spacing
            || (word >> 2) & 31 != 4
            || word >> 7 != 2
        {
            return Err(format!(
                "Inconsistent probe layout {layout:?} and sampling word {word:#x}"
            ));
        }
    }
    let camera = renderer::lumen_scene_lighting::FLumenViewOrigin::new(&view);
    let mut lighting = renderer::lumen_scene_lighting::FLumenSceneLighting::default();
    lighting
        .build_update_lists(&plan, std::slice::from_ref(&mesh), &[camera], 1., false)
        .map_err(|e| format!("Schedule plane lighting: {e}"))?;
    if lighting.direct_tiles != [0, 1]
        || lighting.indirect_tiles != [0, 1]
        || lighting
            .contexts
            .iter()
            .any(|context| context.pages != [0, 1])
    {
        return Err(format!(
            "Unexpected plane lighting tiles {:?}",
            lighting.direct_tiles
        ));
    }
    for _ in 0..2 {
        plan.invalidate_surface_cache(0..mesh.cards.len())
            .map_err(|e| format!("Invalidate resident plane: {e}"))?;
    }
    plan.advance(std::slice::from_ref(&mesh))
        .map_err(|e| format!("Refresh captured plane: {e}"))?;
    if plan.pages.len() != 2 || plan.resident_pages() != 2 || plan.atlas.free_pages() != 1023 {
        return Err("Refresh replaced the resident plane pages".into());
    }
    let plane = std::slice::from_ref(&mesh);
    plan.invalidate_surface_cache(0..mesh.cards.len())
        .map_err(|e| format!("Invalidate before eviction: {e}"))?;
    plan.advance_view(plane, &[[0.; 3]], &task)
        .map_err(|e| format!("Leave card range: {e}"))?;
    if plan.resident_pages() != 0 || plan.atlas.free_pages() != 1024 || !plan.pages.is_empty() {
        return Err("Culled plane retained physical pages".into());
    }
    plan.advance_view(plane, &[transform.translation], &task)
        .map_err(|e| format!("Return to plane: {e}"))?;
    if plan.resident_pages() != 2 || plan.page_table_size() != 2 || plan.atlas.free_pages() != 1023
    {
        return Err("Failed to recycle the plane address range".into());
    }
    check_feedback_pages(&mut plan, plane).map_err(|e| format!("Feedback pages: {e}"))?;
    check_history_projection().map_err(|e| format!("Check surface history: {e}"))?;
    check_sparse_pages().map_err(|e| format!("Check sparse card page table: {e}"))?;
    let mut atlas =
        FLumenSurfaceCacheAllocator::new([2, 1]).map_err(|e| format!("Test atlas: {e}"))?;
    let mut low =
        FLumenSurfaceMipMap::new(&mesh.cards[0], 4, 3).map_err(|e| format!("Low mip: {e}"))?;
    let mut high =
        FLumenSurfaceMipMap::new(&mesh.cards[0], 8, 4).map_err(|e| format!("High mip: {e}"))?;
    low.map_page(0, &mut atlas)
        .map_err(|e| format!("Map parent: {e}"))?;
    high.map_page(1, &mut atlas)
        .map_err(|e| format!("Map detail: {e}"))?;
    high.update_fallback(&low)
        .map_err(|e| format!("Resolve detail: {e}"))?;
    let pages = high.entries();
    if pages[0].sample != low.entries()[0].sample
        || pages[1].sample.map(|s| s.page_index) != Some(5)
        || pages[0].card_uv_rect[2] <= pages[1].card_uv_rect[0]
    {
        return Err("Incorrect fallback or missing page overlap".into());
    }
    high.unmap_page(1, &mut atlas)
        .map_err(|e| format!("Release detail: {e}"))?;
    low.unmap_page(0, &mut atlas)
        .map_err(|e| format!("Release parent: {e}"))?;
    if atlas.free_pages() != 2 {
        return Err("Lumen atlas page leak".into());
    }
    Ok(())
}

/// Exercise clipmap growth, camera drift and frozen origins without creating a device.
fn check_clipmap_camera() {
    use renderer::global_distance_field::{
        FGlobalDistanceFieldViewStateData, num_global_distance_field_clipmaps,
    };
    let mut settings = ue_engine::scalability::FLumenSceneViewSettings::default();
    assert_eq!(num_global_distance_field_clipmaps(settings, 20000.), 4);
    assert_eq!(num_global_distance_field_clipmaps(settings, 40000.), 5);
    assert_eq!(num_global_distance_field_clipmaps(settings, 80000.), 6);
    let mut data = FGlobalDistanceFieldViewStateData::default();
    assert_eq!(
        data.update(settings, [0.; 3], 0., 20000., false)
            .max_card_distance,
        20000.
    );
    settings.fast_camera = true;
    let moved = data.update(settings, [50000., 0., 0.], 1., 20000., true);
    assert_eq!(moved.origin, [80000., 0., 0.]);
    assert_eq!(moved.max_card_distance, settings.culling_radius());
    settings.update_view_origin = false;
    let frozen = data.update(settings, [50000., 0., 0.], 2., 20000., false);
    assert_eq!(data.update(settings, [0.; 3], 3., 20000., false), frozen);
    settings.update_view_origin = true;
    settings.fast_camera = false;
    assert_eq!(
        data.update(settings, [0.; 3], 4., 20000., false).origin,
        [0.; 3]
    );
}

/// Intersect disjoint visibility blocks without merging opposite two-sided determinants.
fn check_mesh_draw_spans() {
    use rhi::{
        ECardMaterialFacing as Facing, ERasterizerCullMode as Mode, FRHIMeshDrawSpan as Span,
    };
    let mut spans = Vec::new();
    for (start, end, mode, facing) in [
        (0, 6, Mode::Clockwise, Facing::Single),
        (6, 12, Mode::Clockwise, Facing::Single),
        (12, 18, Mode::None, Facing::Double),
        (18, 24, Mode::None, Facing::Mirrored),
        (27, 33, Mode::CounterClockwise, Facing::Single),
    ] {
        Span::append(&mut spans, start..end, mode, facing);
    }
    assert_eq!(spans.len(), 4);
    let mut visible = Vec::new();
    Span::intersect(&spans, [0..3, 6..15, 15..30], |span, indices| {
        Span::append(&mut visible, indices, span.cull_mode, span.facing);
    });
    assert_eq!(
        visible
            .iter()
            .map(|s| s.indices.clone())
            .collect::<Vec<_>>(),
        [0..3, 6..12, 12..18, 18..24, 27..30]
    );
    assert_eq!(visible[2].facing.determinant(), 1.);
    assert_eq!(visible[3].facing.determinant(), -1.);
    assert_eq!(visible[4].cull_mode, Mode::CounterClockwise);
}

/// Split mirrored and two-sided draws while keeping gaps and point-light winding intact.
fn check_shadow_commands() {
    check_mesh_draw_spans();
    use rhi::ERasterizerCullMode as Mode;
    let mut face = rhi::FRHIProjectedShadow {
        one_pass_point: true,
        cascade: None,
        light: 0,
        origin: [0.; 3],
        axes: [[0.; 3]; 3],
        scale: 1.,
        near: 0.1,
        transform: [[0.; 4]; 4],
        rect: [0, 0, 128],
        draws: Vec::new(),
    };
    for (first, reverse, double) in [
        (0, false, false),
        (3, false, false),
        (9, false, false),
        (12, true, false),
        (15, true, true),
    ] {
        face.append_shadow_span(1, Mode::for_mesh(double, reverse), first..first + 3);
    }
    assert_eq!(face.draws.len(), 3);
    assert_eq!(face.draws[0].spans, [0..6, 9..12]);
    assert_eq!(face.draws[0].cull_mode, Mode::CounterClockwise);
    assert_eq!(face.draws[1].cull_mode, Mode::Clockwise);
    assert_eq!(face.draws[2].cull_mode, Mode::None);
    face.one_pass_point = false;
    face.append_shadow_span(2, Mode::for_mesh(false, false), 18..21);
    assert_eq!(face.draws[3].cull_mode, Mode::Clockwise);
    let mut draw = rhi::FRHICardDraw {
        negative_determinant: true,
        cull_mode: Mode::Clockwise,
        section: 0,
        first: 0,
        count: 3,
    };
    assert_eq!(draw.facing().determinant(), 0.);
    draw.cull_mode = Mode::None;
    assert_eq!(draw.facing().determinant(), -1.);
    draw.negative_determinant = false;
    assert_eq!(draw.facing().determinant(), 1.);
}

/// Retain explicit native defaults when resolving placed components through two template layers.
fn check_shadow_inheritance() {
    check_shadow_commands();
    use renderer::ray_tracing_instance_mask::FSceneProxyRayTracingMaskInfo;
    use ue_engine::primitive_component::{EFirstPersonPrimitiveType, UPrimitiveComponent};
    use ue_engine::primitive_scene_proxy::FPrimitiveSceneProxy;
    let set = |component: &mut UPrimitiveComponent, name: &str, value: bool| {
        let tag = core_uobject::property::FPropertyTag {
            name: name.into(),
            types: vec!["BoolProperty".into()],
            flags: if value { 16 } else { 0 },
            index: 0,
            data: &[],
        };
        assert!(component.apply_flag(&tag).is_ok(), "Decode {name}");
    };
    let mut parent = UPrimitiveComponent::mesh_defaults();
    set(&mut parent, "CastShadow", false);
    set(&mut parent, "bVisibleInReflections", false);
    set(&mut parent, "bCastHiddenShadow", true);
    let mut child = UPrimitiveComponent::mesh_defaults();
    set(&mut child, "bVisibleInReflections", true);
    child.inherit(&parent);
    let proxy = FPrimitiveSceneProxy::from(child);
    assert!(!proxy.cast_dynamic_shadow && !proxy.cast_static_shadow && !proxy.cast_hidden_shadow);
    let mask = FSceneProxyRayTracingMaskInfo::from(proxy).query_mask();
    assert_eq!(mask.section(Default::default(), 1 << 29), 0x31);
    let mut instance = UPrimitiveComponent::mesh_defaults();
    set(&mut instance, "CastShadow", true);
    instance.inherit(&child);
    let enabled = FPrimitiveSceneProxy::from(instance);
    assert!(
        enabled.cast_dynamic_shadow && enabled.cast_static_shadow && enabled.cast_hidden_shadow
    );
    let mask = FSceneProxyRayTracingMaskInfo::from(enabled).query_mask();
    assert_eq!(mask.section(Default::default(), 1 << 29), 0x35);
    let indirect = FPrimitiveSceneProxy::from(UPrimitiveComponent {
        shadow_indirect_only: true,
        ..instance
    });
    assert!(indirect.cast_static_shadow && !indirect.cast_dynamic_shadow);
    assert!(indirect.needs_distance_field_scene_data(true));
    assert!(!indirect.needs_distance_field_scene_data(false));
    let first = FPrimitiveSceneProxy::from(UPrimitiveComponent {
        first_person_primitive_type: EFirstPersonPrimitiveType::FirstPerson,
        cast_far_shadow: true,
        ..instance
    });
    assert!(!first.cast_static_shadow && !first.cast_dynamic_shadow && !first.cast_far_shadow);
}

/// Check visibility, emissive group admission and distance versus angular culling.
fn check_trace_visibility(view: &ue_engine::FSceneView) {
    check_shadow_inheritance();
    use renderer::ray_tracing_instance_culling::{ECullingMode, FRayTracingCullingParameters};
    use ue_engine::primitive_component::UPrimitiveComponent;
    use ue_engine::primitive_scene_proxy::{FLumenPrimitiveTracing, FPrimitiveSceneProxy};
    let component = UPrimitiveComponent {
        hidden_in_game: true,
        emissive_light_source: true,
        affect_indirect_lighting_while_hidden: true,
        ..Default::default()
    };
    let tracing = FLumenPrimitiveTracing {
        hardware_ray_tracing: true,
        ray_tracing_allowed: true,
        has_ray_tracing_representation: true,
        ..Default::default()
    };
    let proxy = FPrimitiveSceneProxy::from(component);
    use renderer::ray_tracing_instance_mask::FSceneProxyRayTracingMaskInfo;
    let hidden = FSceneProxyRayTracingMaskInfo::from(proxy);
    assert!(hidden.visible_to_indirect && hidden.visible_to_reflections);
    assert!(!hidden.visible_to_shadow && !hidden.visible_to_camera);
    let shadow =
        FSceneProxyRayTracingMaskInfo::from(FPrimitiveSceneProxy::from(UPrimitiveComponent {
            cast_shadow: true,
            cast_hidden_shadow: true,
            visible_in_reflections: false,
            ..component
        }));
    assert!(shadow.visible_to_shadow && !shadow.visible_to_reflections);
    let world_proxy = FPrimitiveSceneProxy::from(UPrimitiveComponent {
        first_person_primitive_type:
            ue_engine::primitive_component::EFirstPersonPrimitiveType::WorldSpaceRepresentation,
        cast_hidden_shadow: true,
        ..Default::default()
    });
    assert!(!world_proxy.cast_hidden_shadow);
    let world = FSceneProxyRayTracingMaskInfo::from(world_proxy).query_mask();
    assert_eq!(world.section(Default::default(), 1 << 29), 0x80);
    assert_eq!(world.section(Default::default(), 1 << 31), 0);
    assert!(proxy.visible_in_lumen_scene(tracing));
    assert_eq!(proxy.lighting_channel_mask, 1);
    let disabled = FPrimitiveSceneProxy::from(UPrimitiveComponent {
        affect_dynamic_indirect_lighting: false,
        ..component
    });
    assert!(!disabled.visible_in_lumen_scene(tracing));
    let mut transform = FTransform::identity();
    transform.translation = view.origin.map(f64::from);
    transform.translation[0] += 1000.;
    let bounds = ue_core::box_sphere_bounds::FBoxSphereBounds::from_points(&[[-3.; 3], [3.; 3]]);
    let group = renderer::lumen_scene::FLumenPrimitiveGroupCullingInfo::from_instance(
        bounds,
        1.,
        transform,
        proxy.emissive_light_source,
    );
    assert!(group.is_some());
    let world = bounds.transform_by(transform);
    let mut params =
        FRayTracingCullingParameters::new(view, ECullingMode::DistanceOrSolidAngle, 1.);
    assert!(params.should_cull_bounds(&world, 0., false));
    params.mode = ECullingMode::DistanceAndSolidAngle;
    assert!(!params.should_cull_bounds(&world, 0., false));
    assert!(params.should_cull_bounds(&world, 2000., false));
}

/// Exercise packed feedback, hit thresholds, sparse fallback and address reuse.
fn check_feedback_pages(
    plan: &mut FLumenCardRenderer,
    meshes: &[FLumenMeshCards],
) -> Result<(), String> {
    let feedback = rhi::FRHISurfaceCacheFeedback::default();
    let params = rhi::FRHISurfaceCacheFeedbackParameters {
        tile_size: 8,
        unique_elements: 128,
        ..Default::default()
    };
    assert_eq!(params.capacity([1307, 706])?, 164 * 89);
    assert_eq!(params.tile_word([7, 3])?, 0x70307);
    assert!(params.tile_word([8, 0]).is_err());
    let mut requests = [0u8; 16];
    requests[..4].copy_from_slice(&1u32.to_le_bytes());
    let usage = [7u32, 0, 0, 0, 9, 0].map(u32::to_le_bytes).concat();
    feedback
        .publish_with_usage(128, &requests, &usage)
        .map_err(|e| format!("Publish lighting usage: {e}"))?;
    assert!(
        feedback
            .publish_with_usage(128, &requests, &usage[..7])
            .is_err()
    );
    let received = feedback
        .take()
        .map_err(|e| format!("Read lighting usage: {e}"))?
        .ok_or("Missing completed lighting usage")?;
    assert_eq!(received.high_res_last_used, [7, 0, 9]);
    assert_eq!(received.samples.len(), 1);
    let submit = |plan: &mut FLumenCardRenderer, hits: u32| -> Result<(), String> {
        let mut data = Vec::new();
        data.extend_from_slice(&2u32.to_le_bytes());
        data.extend_from_slice(&0u32.to_le_bytes());
        data.extend_from_slice(&(8u32 << 24).to_le_bytes());
        data.extend_from_slice(&(1u32 | (hits << 16)).to_le_bytes());
        plan.feedback()
            .publish(128, &data)
            .map_err(|e| format!("Publish card samples: {e}"))?;
        plan.advance(meshes)
            .map_err(|e| format!("Advance feedback: {e}"))
    };
    submit(plan, 16).map_err(|e| format!("Reject low usage: {e}"))?;
    assert!(plan.high_res_mip(0).is_none());
    submit(plan, 18).map_err(|e| format!("Bound feedback allocator: {e}"))?;
    let mip = plan
        .high_res_mip(0)
        .ok_or("No requested high resolution mip")?;
    assert!(mip.entries()[1].physical_rect().is_some());
    assert!(mip.entries()[0].physical_rect().is_none());
    assert!(mip.entries().iter().all(|entry| entry.sample.is_some()));
    assert_eq!(plan.resident_pages(), 3);
    let size = plan.page_table_size();
    submit(plan, 17).map_err(|e| format!("Touch existing page: {e}"))?;
    assert_eq!(plan.page_table_size(), size);
    assert_eq!(plan.resident_pages(), 3);
    Ok(())
}

/// Verify deferred hole merging, first fit, stable live indices and tail trimming.
fn check_sparse_pages() -> Result<(), String> {
    use renderer::lumen_sparse_span_array::TSparseSpanArray;
    let mut pages = TSparseSpanArray::default();
    let left = pages
        .add_span(3, |i| i)
        .map_err(|e| format!("Reserve left: {e}"))?;
    let middle = pages
        .add_span(2, |i| i + 3)
        .map_err(|e| format!("Reserve middle: {e}"))?;
    let right = pages
        .add_span(3, |i| i + 5)
        .map_err(|e| format!("Reserve right: {e}"))?;
    pages
        .remove_span(middle)
        .map_err(|e| format!("Free middle: {e}"))?;
    pages.consolidate();
    pages
        .remove_span(left)
        .map_err(|e| format!("Free left: {e}"))?;
    let old = pages
        .add_span(2, |i| 10 + i)
        .map_err(|e| format!("Reuse old span: {e}"))?;
    assert_eq!(old, 3..5);
    assert_eq!(pages.get(7), Some(&7));
    pages
        .remove_span(right)
        .map_err(|e| format!("Free right: {e}"))?;
    pages.consolidate();
    assert_eq!((pages.num(), pages.allocated_count()), (5, 2));
    assert_eq!(pages.get(0), None);
    let mut spans = ue_engine::span_allocator::FSpanAllocator::new(true);
    let allocated = spans
        .allocate(8)
        .map_err(|e| format!("Reserve range: {e}"))?;
    spans
        .free(allocated)
        .map_err(|e| format!("Free range: {e}"))?;
    assert_eq!(spans.stats().largest_hole, 8);
    spans.consolidate();
    assert_eq!((spans.max_size(), spans.allocated_count()), (8, 0));
    Ok(())
}

/// Exercise an old multi-page mip, a fresh page and atlas invalidation in the same batch.
fn check_history_projection() -> Result<(), String> {
    let mut previous = [0u8; 7 * 16];
    previous[72..76].copy_from_slice(&0x0001_0002u32.to_le_bytes());
    previous[76..80].copy_from_slice(&1u32.to_le_bytes());
    let page = rhi::FRHICardPage {
        resample_last_lighting: true,
        copy_card_index: None,
        axis_x_flipped: false,
        retain_in_place: false,
        card_uv_rect: [0.5, 0., 1., 1.],
        card_index: 0,
        page_index: 1,
        rect: [[8, 16], [24, 32]],
        destination: [[64, 64], [80, 80]],
        transform: [[0.; 4]; 4],
        view: [[0.; 4]; 12],
        sections: Vec::new(),
    };
    let fresh = rhi::FRHICardPage {
        resample_last_lighting: false,
        rect: [[32, 16], [40, 24]],
        destination: [[80, 64], [88, 72]],
        page_index: 2,
        ..page.clone()
    };
    let shared = rhi::FRHICardPage {
        copy_card_index: Some(0),
        axis_x_flipped: true,
        ..fresh.clone()
    };
    assert_eq!(shared.history_rows(false)[0], [u32::MAX, 0x8000_0001, 0, 0]);
    assert_eq!(shared.history_rows(true)[0], [u32::MAX, 0, 0, 0]);
    let mut capture = rhi::FRHICardCapture {
        previous_cards: previous.into(),
        previous_page_table: [0u8; 32].into(),
        pages: vec![page, fresh],
        ..Default::default()
    };
    let (pages, tiles) = capture
        .resample_work_lists(false)
        .map_err(|e| format!("Pack resized pages: {e}"))?;
    assert_eq!(&pages[..4], &0u32.to_le_bytes());
    assert_eq!(&pages[16..20], &0.5f32.to_le_bytes());
    assert_eq!(&pages[32..36], &u32::MAX.to_le_bytes());
    assert_eq!(
        tiles,
        [0u32, 1, 16, 17, 256].map(u32::to_le_bytes).as_flattened()
    );
    capture.previous_page_table = [0u8; 16].into();
    assert!(capture.resample_work_lists(false).is_err());
    let (reset, _) = capture
        .resample_work_lists(true)
        .map_err(|e| format!("Clear invalidated mip: {e}"))?;
    assert_eq!(&reset[..4], &u32::MAX.to_le_bytes());
    Ok(())
}

/// Verify multi-cell surfel spans, card Z margin clamping, and inline AHS traversal bits.
fn check_card_span_and_ahs() -> Result<(), String> {
    let settings = rhi::FRHILumenRayTracingSettings {
        mode: rhi::ERHIAvoidSelfIntersectionsMode::Automatic,
        max_iterations: 8192,
        mesh_section_visibility_test: true,
        force_two_sided_shadows: false,
        direct_shadow_bias: [1., 1.],
        skip_distances: [5., 1.],
        min_sample_distance: 10.,
        surface_cache_depth_bias: 10.,
        screen_probe_bias: [0.1, 0.1, 8.],
    };
    assert_eq!(settings.traversal_word(false)? >> 30, 1);
    assert_eq!(settings.traversal_word(true)? >> 30, 2);
    let params = FClusteringParams {
        max_lumen_mesh_cards: 12,
        min_density: 0.2,
        normal_threshold: 0.25,
    };
    let lower = [
        [-20., -20., 0.],
        [20., -20., 0.],
        [20., 20., 0.],
        [-20., 20., 0.],
    ];
    let upper = [
        [-20., -20., 25.],
        [20., -20., 25.],
        [20., 20., 25.],
        [-20., 20., 25.],
    ];
    let faces = [
        [lower[0], lower[1], lower[2]],
        [lower[0], lower[2], lower[3]],
        [upper[0], upper[1], upper[2]],
        [upper[0], upper[2], upper[3]],
    ];
    let data = params.build_mesh_cards(&faces, &[true; 4])?;
    let z_cards: Vec<_> = data
        .mesh_cards_build_data
        .card_build_data
        .iter()
        .filter(|card| card.axis_aligned_direction_index >= 4)
        .collect();
    assert!(!z_cards.is_empty());
    for card in z_cards {
        assert!(card.obb.extent[0] <= 20.001 && card.obb.extent[1] <= 20.001);
        assert!(card.obb.origin[2] + card.obb.extent[2] <= 35.001);
        assert!(card.obb.origin[2] - card.obb.extent[2] >= -10.001);
    }
    Ok(())
}
