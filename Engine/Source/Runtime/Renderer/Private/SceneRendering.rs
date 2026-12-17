#[path = "BasePassRendering.rs"]
mod base_pass;
#[path = "Decals/DecalRendering.rs"]
mod decal_rendering;
#[path = "DistanceFieldObjectManagement.rs"]
pub mod distance_field_object_management;
#[path = "DistanceFieldStreaming.rs"]
pub mod distance_field_streaming;
#[path = "FogRendering.rs"]
pub mod fog_rendering;
#[path = "Froxel/FroxelGridUtils.rs"]
pub mod froxel_grid_utils;
#[path = "GlobalDistanceField.rs"]
pub mod global_distance_field;
#[path = "LightRendering.rs"]
mod light_rendering;
#[path = "SceneCore.rs"]
pub mod scene_core;
#[path = "SimpleElementRenderer.rs"]
mod simple_elements;
#[path = "TranslucentLighting.rs"]
mod translucent_lighting;
#[path = "VolumetricFog.rs"]
pub mod volumetric_fog;
#[path = "VolumetricFogVoxelization.rs"]
mod volumetric_fog_voxelization;
pub use translucent_lighting::FTranslucencyLightingVolume;
#[path = "BlueNoise.rs"]
mod blue_noise;
#[path = "MeshPassProcessor.rs"]
mod mesh_pass;
#[path = "SkeletalMeshRendering.rs"]
mod skeletal_mesh;
#[path = "SystemTextures.rs"]
pub mod system_textures;
#[path = "Streaming/TextureStreamingManager.rs"]
mod texture_streaming;
pub use rhi::FRHIMeshPreview;
pub use skeletal_mesh::FSkeletalMeshSceneProxy;
#[path = "PostProcess/PostProcessCombineLUTs.rs"]
pub mod combine_luts;
#[path = "PostProcess/PostProcessEyeAdaptation.rs"]
pub mod eye_adaptation;
#[path = "HitProxyRendering.rs"]
mod hit_proxy_rendering;
#[path = "Lumen/LumenHardwareRayTracingMaterials.rs"]
pub mod lumen_hardware_ray_tracing_materials;
#[path = "Lumen/LumenMeshCards.rs"]
pub mod lumen_mesh_cards;
#[path = "Lumen/LumenRadiosity.rs"]
mod lumen_radiosity;
#[path = "Lumen/LumenReflections.rs"]
mod lumen_reflections;
#[path = "Lumen/LumenScene.rs"]
pub mod lumen_scene;
#[path = "Lumen/LumenSceneCardCapture.rs"]
pub mod lumen_scene_card_capture;
#[path = "Lumen/LumenSceneDirectLighting.rs"]
mod lumen_scene_direct_lighting;
#[path = "Lumen/LumenSceneLighting.rs"]
pub mod lumen_scene_lighting;
#[path = "Lumen/LumenSceneRendering.rs"]
pub mod lumen_scene_rendering;
#[path = "Lumen/LumenScreenProbeGather.rs"]
mod lumen_screen_probe_gather;
#[path = "Lumen/LumenSparseSpanArray.rs"]
pub mod lumen_sparse_span_array;
#[path = "Lumen/LumenSurfaceCacheFeedback.rs"]
pub mod lumen_surface_cache_feedback;
#[path = "Lumen/LumenTracingUtils.rs"]
mod lumen_tracing_utils;
#[path = "PostProcess/PostProcessAA.rs"]
pub mod post_process_aa;
#[path = "PostProcess/PostProcessUpscale.rs"]
pub mod post_process_upscale;
#[path = "RayTracing/RayTracingInstanceCulling.rs"]
pub mod ray_tracing_instance_culling;
#[path = "RayTracing/RayTracingInstanceMask.rs"]
pub mod ray_tracing_instance_mask;
#[path = "RayTracing/RayTracingScene.rs"]
pub mod ray_tracing_scene;
#[path = "SceneViewState.rs"]
pub mod scene_view_state;
use scene_view_state::FSceneViewState;
#[path = "SkyAtmosphereRendering.rs"]
pub mod sky_atmosphere;
use render_core::{FShaderParameters, vertex::FVertexFactory};

/// Declare primary view dependencies after the backend has selected its resident features.
pub fn build_scene_graph(
    graph: &mut render_core::render_graph_builder::FRDGBuilder<'_, rhi::ERHIScenePass>,
    view: rhi::FRHISceneGraph,
) -> Result<(), String> {
    use render_core::render_graph_definitions::ERDGPassFlags as F;
    use render_core::render_graph_resources::{FRDGBufferDesc, FRDGTextureDesc};
    use rhi::ERHIScenePass as Pass;

    let surface = |format| FRDGTextureDesc::texture_2d(view.extent, format);
    let pixels = view.extent[0]
        .checked_mul(view.extent[1])
        .ok_or("Primary view storage overflow")?;
    let color = FRDGBufferDesc {
        bytes_per_element: 8,
        elements: pixels,
    };
    let output = graph.create_buffer("EditorDisplay", color)?;
    graph.queue_buffer_extraction(output);
    let atlas = view
        .shadow_extent
        .map(|size| {
            graph.create_texture(
                "ShadowDepthAtlas",
                FRDGTextureDesc::texture_2d(size, "PF_R32_FLOAT"),
            )
        })
        .transpose()
        .map_err(|e| format!("Shadow atlas: {e}"))?;
    let shadow = graph.add_pass("ShadowDepths", F::RASTER, |p| {
        if let Some(depth) = atlas {
            p.depth(depth, true, false)?;
        }
        Ok(Pass::ShadowDepth)
    })?;
    if !view.deferred {
        let base = graph.add_pass("BasePass", F::RASTER, |_| Ok(Pass::BasePass))?;
        let gather = graph.add_pass("ScreenProbeGather", F::COMPUTE, |_| {
            Ok(Pass::ScreenProbeGather)
        })?;
        let primary = graph.add_pass("Primary", F::COMPUTE, |p| {
            p.buffer_uav(output, false)?;
            Ok(Pass::Primary)
        })?;
        graph.add_pass_dependency(shadow, base)?;
        graph.add_pass_dependency(base, gather)?;
        graph.add_pass_dependency(gather, primary)?;
        return Ok(());
    }

    let depth = graph.create_texture("SceneDepth", surface("PF_DepthStencil"))?;
    let gbuffer = [
        graph.create_texture("GBufferA", surface("PF_A2B10G10R10"))?,
        graph.create_texture("GBufferB", surface("PF_R8G8B8A8"))?,
        graph.create_texture("GBufferC", surface("PF_R8G8B8A8"))?,
        graph.create_texture("Emissive", surface("PF_FloatRGBA"))?,
        graph.create_texture("GBufferD", surface("PF_R8G8B8A8"))?,
        graph.create_texture("PrimitiveId", surface("PF_R32_FLOAT"))?,
    ];
    let translucency = graph.create_texture("Translucency", surface("PF_FloatRGBA"))?;
    let overlays = [
        graph.create_texture("EditorPrimitiveColor", surface("PF_R8G8B8A8"))?,
        graph.create_texture("SelectionDepth", surface("PF_R32_FLOAT"))?,
    ];
    let base = graph.add_pass("BasePass", F::RASTER, |p| {
        for target in overlays {
            p.rtv(target, false)?;
        }
        p.depth(depth, true, false)?;
        for target in gbuffer {
            p.rtv(target, false)?;
        }
        Ok(Pass::BasePass)
    })?;
    graph.add_pass_dependency(shadow, base)?;
    let hierarchy = if view.screen_probes || view.reflections {
        let layout = render_core::hzb::FHZBLayout::new(view.extent)
            .map_err(|e| format!("Declare scene HZB: {e}"))?;
        let elements =
            u32::try_from(layout.bytes() / 8).map_err(|e| format!("Depth pair count: {e}"))?;
        let hzb = graph.create_buffer(
            "HZB",
            FRDGBufferDesc {
                bytes_per_element: 8,
                elements,
            },
        )?;
        graph.add_pass("BuildHZB", F::COMPUTE, |p| {
            p.srv(depth)?;
            p.buffer_uav(hzb, false)?;
            Ok(Pass::Hzb)
        })?;
        Some(hzb)
    } else {
        None
    };
    let gather = if view.screen_probes {
        let indirect = graph.create_buffer("DiffuseIndirect", color)?;
        let probes = graph.add_pass("Lumen/ScreenProbeGather", F::COMPUTE, |p| {
            if let Some(shadow) = atlas {
                p.srv(shadow)?;
            }
            p.srv(depth)?;
            if let Some(hzb) = hierarchy {
                p.buffer_srv(hzb)?;
            }
            for texture in gbuffer {
                p.srv(texture)?;
            }
            p.buffer_uav(indirect, false)?;
            Ok(Pass::ScreenProbeGather)
        })?;
        graph.add_pass_dependency(shadow, probes)?;
        Some(indirect)
    } else {
        None
    };

    let lighting = graph.create_buffer("DeferredLighting", color)?;
    let deferred = graph.add_pass("DeferredLighting", F::COMPUTE, |p| {
        if let Some(shadow) = atlas {
            p.srv(shadow)?;
        }
        p.srv(depth)?;
        for texture in gbuffer {
            p.srv(texture)?;
        }
        if let Some(probes) = gather {
            p.buffer_srv(probes)?;
        }
        p.buffer_uav(lighting, false)?;
        Ok(Pass::DeferredLighting)
    })?;
    graph.add_pass_dependency(shadow, deferred)?;
    let linear = if view.reflections {
        let resolved = graph.create_buffer("ReflectionResolve", color)?;
        graph.add_pass("Lumen/Reflections", F::COMPUTE, |p| {
            p.srv(depth)?;
            if let Some(hzb) = hierarchy {
                p.buffer_srv(hzb)?;
            }
            for texture in gbuffer {
                p.srv(texture)?;
            }
            p.buffer_srv(lighting)?;
            p.buffer_uav(resolved, false)?;
            Ok(Pass::Reflections)
        })?;
        resolved
    } else {
        lighting
    };
    graph.add_pass("FogAndSceneHistory", F::COMPUTE, |p| {
        p.srv(depth)?;
        p.buffer_uav(linear, true)?;
        Ok(Pass::Fog)
    })?;
    graph.add_pass("Translucency", F::RASTER, |p| {
        p.rtv(translucency, false)?;
        p.depth(depth, false, false)?;
        p.buffer_srv(linear)?;
        Ok(Pass::Translucency)
    })?;
    graph.add_pass("PostProcessing", F::COMPUTE, |p| {
        p.buffer_srv(linear)?;
        p.srv(translucency)?;
        for input in overlays {
            p.srv(input)?;
        }
        p.buffer_uav(output, false)?;
        Ok(Pass::PostProcessing)
    })?;
    if view.dump {
        graph.add_pass("DumpGPU/EditorDisplay", F::READBACK, |p| {
            p.copy_buffer(output, false)?;
            Ok(Pass::DumpGpu)
        })?;
    }
    Ok(())
}
use rhi::{FDynamicRHI, FRHIFrame};
use sky_atmosphere::FSkyAtmosphereSceneProxy;
use ue_engine::{FSceneView, UWorld, material_compiler::FMaterialShader};

struct FViewInputs<'a, 'b> {
    surface_cache: ue_engine::scalability::FSurfaceCacheSettings,
    hardware: ue_engine::scalability::FLumenHardwareRayTracingSettings,
    tracing: ue_engine::scalability::FLumenTracingSettings,
    view: &'a FSceneView,
    opaque: bool,
    clock: [f32; 2],
    shadows: &'b [rhi::FRHIProjectedShadow],
    capture_sections: &'b [rhi::FRHIGBufferSection],
    local: &'b [light_rendering::FLocalLightSceneProxy],
    card_lights: Option<&'b mut lumen_scene_direct_lighting::FLumenDirectLightingTaskData>,
}

#[derive(Default)]
pub struct FRenderTimings {
    pub planned_card_pages: usize,
    pub gbuffer_triangles: usize,
    pub gbuffer_vertices: usize,
    pub raster_triangles: usize,
    pub raster_draws: usize,
    pub translucent_triangles: usize,
    pub particle_triangles: usize,
    pub dynamic_triangles: usize,
    pub card_fallback_triangles: usize,
    pub local_lights: usize,
    pub local_light_pairs: usize,
    pub shadow_faces: usize,
    pub shadow_triangles: usize,
    pub gbuffer_views: usize,
    pub deferred: bool,
    pub base_pass_fallback: Option<String>,
    pub culled_primitives: usize,
    pub scene: std::time::Duration,
    pub submission: std::time::Duration,
    pub scene_bytes: usize,
    pub resident_textures: usize,
    pub shared_textures: usize,
    pub evicted_mips: usize,
    pub reused_culling: usize,
    pub rejected_tiles: usize,
}

pub struct FSceneRenderer {
    pub quality: ue_engine::scalability::FQualityLevels,
    pub backend: Box<dyn FDynamicRHI>,
    states: Vec<FSceneViewState>,
    mesh_pass: mesh_pass::FMeshPassProcessor,
    start: std::time::Instant,
    game_time: Option<f32>,
    hardware_visualization: bool,
    upload: FShaderParameters,
    material: Option<FMaterialShader>,
}
impl FSceneRenderer {
    /// Choose the shader graph shared by the largest group of visible mesh instances.
    pub fn primary_material(world: &UWorld) -> Result<Option<(FMaterialShader, usize)>, String> {
        // Mounted raster passes compile their own material graphs and use the generic compute fallback.
        if world.partition.is_some()
            && render_core::global::FGlobalShader::external_root().is_some()
        {
            return Ok(None);
        }
        let Some(scene) = &world.geometry else {
            return Ok(None);
        };
        let mut usage = std::collections::BTreeMap::new();
        for p in scene
            .components
            .iter()
            .flatten()
            .flat_map(|c| c.batches(false))
            .filter(|b| !b.is_empty() && !b.is_volume())
            .filter_map(|c| c.resource()?.program.as_deref())
        {
            let shader = ue_engine::material_compiler::FMaterialShader::translate(p)
                .map_err(|e| format!("Translate scene material: {e}"))?;
            *usage.entry(shader).or_insert(0usize) += 1;
        }
        Ok(usage.into_iter().max_by_key(|(_, count)| *count))
    }

    /// Retain independent visibility history for each viewport in a family.
    pub fn new(backend: Box<dyn FDynamicRHI>) -> Self {
        Self {
            backend,
            states: Vec::new(),
            quality: Default::default(),
            upload: Default::default(),
            material: None,
            mesh_pass: Default::default(),
            start: std::time::Instant::now(),
            game_time: None,
            hardware_visualization: true,
        }
    }

    /// Select the programmable reference path when comparing material permutations.
    pub fn set_hardware_visualization(&mut self, enabled: bool) {
        self.hardware_visualization = enabled;
    }

    /// Supply simulation time for paused, replayed and fixed-step worlds.
    pub fn set_game_time(&mut self, seconds: Option<f32>) -> Result<(), String> {
        if seconds.is_some_and(|s| !s.is_finite()) {
            return Err("Invalid simulation time".into());
        }
        self.game_time = seconds;
        Ok(())
    }

    /// Pair the renderer with the material permutation built into the primary pipeline.
    pub fn with_material(mut self, material: Option<FMaterialShader>) -> Self {
        self.material = material;
        self
    }

    /// Pack camera vectors and visible primitives into the shader's row layout.
    fn parameters<'a>(
        (data, layout): (&mut FShaderParameters, &mut rhi::FRHISceneLayout<'a>),
        material: Option<&FMaterialShader>,
        state: &mut FSceneViewState,
        timings: &mut FRenderTimings,
        FViewInputs {
            surface_cache,
            hardware,
            tracing,
            view,
            opaque,
            clock,
            capture_sections,
            shadows,
            local,
            mut card_lights,
        }: FViewInputs<'a, '_>,
        world: &'a UWorld,
        size: (u32, u32),
    ) -> Result<(), String> {
        let width = size.0;
        let start = layout.byte_count();
        data.push(
            view.origin,
            if view.parallel {
                -view.focal
            } else {
                view.focal
            },
        );
        data.push(view.right, view.center[0]);
        data.push(view.up, view.center[1]);
        data.push(view.forward, view.mode as i32 as f32);
        let mut draws = Vec::new();
        if !opaque && view.mode != ue_engine::EViewModeIndex::BrushWireframe {
            for entry in view.primitives(world) {
                let (i, actor) = (entry.owner, entry.actor);
                if world.geometry.is_some() {
                    let shape = entry.mesh.ok_or_else(|| format!("No mesh for actor {i}"))?;
                    if shape.is_distance_culled(view.origin) {
                        continue;
                    }
                    draws.extend(
                        shape
                            .batches(view.surface_override.is_some())
                            .filter(|b| view.surface_override.is_some() || !b.is_volume())
                            .map(|batch| (i, actor, Some(batch), entry.cast_shadow)),
                    );
                } else {
                    draws.push((i, actor, None, entry.cast_shadow))
                }
            }
        }
        if start == 0 {
            layout
                .primitive_labels
                .extend(draws.iter().map(|(_, actor, batch, _)| {
                    (
                        actor.label.as_str(),
                        batch.map_or("", |b| b.mesh.package.as_str()),
                    )
                }));
        }
        let count = draws.len();
        let preview = view.material_preview;
        let lights = world
            .partition
            .as_ref()
            .map_or(&[][..], |p| p.lights.as_slice());
        let filtered;
        let lights = if lights.iter().any(|l| view.hidden(world, l.owner)) {
            filtered = lights
                .iter()
                .filter(|l| !view.hidden(world, l.owner))
                .cloned()
                .collect::<Vec<_>>();
            filtered.as_slice()
        } else {
            lights
        };
        let atmosphere = world.partition.as_ref().and_then(|p| {
            let sky = p
                .atmospheres
                .iter()
                .find(|s| s.visible && s.main_pass && !view.hidden(world, s.owner))?;
            let sun = lights
                .iter()
                .filter(|l| {
                    l.visible
                        && l.affects_world
                        && l.atmosphere_sun_light
                        && l.atmosphere_sun_light_index == 0
                })
                .max_by(|a, b| a.intensity.total_cmp(&b.intensity))?;
            Some(FSkyAtmosphereSceneProxy { sky, sun })
        });
        let second_light = lights
            .iter()
            .filter(|light| {
                light.visible
                    && light.affects_world
                    && light.atmosphere_sun_light
                    && light.atmosphere_sun_light_index == 1
            })
            .max_by(|a, b| a.intensity.total_cmp(&b.intensity));
        let sky_rows = usize::from(atmosphere.is_some())
            * (2 + 3 * FSkyAtmosphereSceneProxy::SAMPLES + FSkyAtmosphereSceneProxy::CAPTURE_ROWS);
        let fog = volumetric_fog::visible(world, view);
        let fog_rows = usize::from(fog.is_some()) * fog_rendering::FFogView::ROWS;
        let sky_light = world.partition.as_ref().and_then(|p| {
            let light = p.sky_lights.iter().find(|l| {
                l.captured_scene && !view.hidden(world, l.owner) && l.visible && l.affects_world
            })?;
            Some((light, p.transforms.get(light.owner)?.translation[2] as f32))
        });
        let sh_rows = usize::from(
            world
                .partition
                .as_ref()
                .is_some_and(|p| !p.sky_lights.is_empty()),
        ) * 9;
        let mut response = view.post_process.clone();
        let exposure = response.auto_exposure_bias.exp2();
        response.auto_exposure_bias = 0.;
        let film = response.film_table();
        let draw_grid = view.grid && (view.parallel || view.grid_transform.is_some());
        let mut adjusted = Vec::new();
        for &(_, actor, batch, _) in &draws {
            if batch.is_some_and(|b| b.is_empty()) {
                adjusted.push(Some(ue_engine::AActor {
                    location: actor.location,
                    size: [0.; 3],
                    label: String::new(),
                    visible: false,
                }));
                continue;
            }
            let bound = batch
                .and_then(|batch| batch.bounds())
                .map(|(location, size)| ue_engine::AActor {
                    location,
                    size,
                    label: String::new(),
                    visible: actor.visible,
                });
            adjusted.push(bound);
        }
        let candidates: Vec<_> = draws
            .iter()
            .zip(&adjusted)
            .map(|(&(_, actor, _, _), bound)| bound.as_ref().unwrap_or(actor))
            .collect();
        let projected = lights.iter().enumerate().all(|(index, light)| {
            !light.cast_shadows
                || shadows
                    .iter()
                    .any(|face| face.cascade.is_some() && face.light == index)
        });
        let scene_id =
            state.distance_field_scene(world.map_package.as_deref().or(world.map_name.as_deref()));
        let field_frame = u64::from(state.next_frame_index(view));
        let shadow_lights = if projected { &[][..] } else { lights };
        let coverage = (
            size.0.max(view.rect.max.x.max(0) as u32),
            size.1.max(view.rect.max.y.max(0) as u32),
        );
        let (bins, reused) = state
            .culling
            .update(view, coverage, &candidates, shadow_lights);
        timings.reused_culling += usize::from(reused);
        timings.rejected_tiles += bins.rejected_tiles;
        timings.local_lights += local.len();
        let light_masks = light_rendering::FLightInteractionMask::build(local, &candidates);
        timings.local_light_pairs += light_masks.interactions;
        let mut offset = film.len()
            + light_rendering::FLocalLightSceneProxy::STRIDE * local.len()
            + bins.row_count()
            + 2
            + usize::from(draw_grid) * 3
            + sh_rows
            + fog_rows
            + sky_rows
            + 7
            + count * 5
            + usize::from(preview.is_some()) * 4
            + 2 * lights.len();
        let local_mask_base = if light_masks.is_empty() { 0 } else { offset };
        offset += light_masks.row_count();
        let sky_parameters = lumen_tracing_utils::FLumenCardTracingParameters::new(view, tracing);
        let sky_parameters_base = offset;
        if sh_rows > 0 {
            offset += sky_parameters.row_count();
        }
        let shadow_base = offset;
        let local_count = shadows.partition_point(|face| face.cascade.is_none());
        let (local_faces, cascades) = shadows.split_at(local_count);
        let cascade_base = shadow_base + 5 * local_count;
        offset = cascade_base + 7 * cascades.len();
        let ray_scene = &mut state.ray_scene;
        ray_scene
            .update(&candidates)
            .map_err(|e| format!("Build ray tracing scene: {e}"))?;
        let ray_culling = ray_tracing_instance_culling::FRayTracingCullingParameters::from_settings(
            view,
            surface_cache.scene_view,
        );
        if start == 0
            && (ray_scene.row_count() == 0 || !view.post_process.lumen_hardware_ray_tracing)
        {
            state.surface_cache = None;
        }
        if start == 0 {
            let update = global_distance_field::FGlobalDistanceFieldUpdate {
                frame: field_frame,
                scene: scene_id,
                settings: surface_cache.scene_view,
                origin: view.origin.map(f64::from),
                time: clock[0],
                distance: view.post_process.lumen_scene_view_distance,
                modified: [&[], &[]],
                pending_heightfields: &[],
                pending_mesh_streaming: false,
                force_full: false,
                force_streaming: false,
            };
            if view.post_process.lumen_gi
                && !view.post_process.lumen_hardware_ray_tracing
                && !opaque
            {
                let batches = draws
                    .iter()
                    .filter_map(|(_, _, batch, shadow)| batch.map(|b| (b, *shadow)));
                distance_field_object_management::FDistanceFieldSceneData::update(
                    &mut state.distance_field_scene_data,
                    &mut state.global_distance_field,
                    update,
                    batches,
                )
                .map_err(|e| format!("Prepare mesh fields for {scene_id:?}: {e}"))?;
            } else {
                state.distance_field_scene_data = None;
                if ray_scene.row_count() != 0 {
                    state
                        .global_distance_field
                        .update(update)
                        .map_err(|e| format!("Update global field for scene {scene_id:?}: {e}"))?;
                }
            }
        }
        if ray_scene.row_count() != 0 && view.post_process.lumen_hardware_ray_tracing && start == 0
        {
            let card_view = state
                .global_distance_field
                .card_view(ray_culling.mode != ray_tracing_instance_culling::ECullingMode::Disabled)
                .ok_or("No clipmap camera for Lumen cards")?;
            let scene = lumen_mesh_cards::FLumenSceneFrameTemporaries::prepare(
                &mut state.surface_cache,
                draws.iter().map(|(_, _, batch, _)| *batch),
                view,
                surface_cache,
                card_view,
                capture_sections,
            )
            .map_err(|e| format!("Prepare Lumen mesh cards: {e}"))?;
            timings.planned_card_pages += scene.planned_pages();
        }
        let root = if ray_scene.row_count() == 0 {
            0
        } else {
            u32::try_from(offset).map_err(|e| format!("Ray scene address: {e}"))?
        };
        offset += ray_scene.row_count();
        let volumes = if fog.is_some_and(|(layer, _)| layer.volumetric) {
            volumetric_fog_voxelization::FVolumeMeshBatch::collect(view, world)
                .map_err(|e| format!("Collect volumetric primitives: {e}"))?
        } else {
            Vec::new()
        };
        let fog_lights = offset;
        if fog.is_some_and(|(layer, _)| layer.volumetric) {
            offset += volumetric_fog_voxelization::FVolumeMeshBatch::rows(&volumes);
            offset += (lights.len() + local.len()).div_ceil(4);
        }
        let sprites = simple_elements::FBatchedElements::collect(view, world);
        let sprite_base = if sprites.row_count() > 0 { offset } else { 0 };
        offset += sprites.row_count();
        data.push(
            [
                count as f32,
                f32::from(view.grid) + f32::from(draw_grid),
                width as f32,
            ],
            f32::from(world.geometry.is_some()) + 2. * f32::from(preview.is_some()),
        );
        // Keep both projection axes and their inverses available to every scene pass.
        data.push(
            [view.focal, view.focal_y(), view.focal.recip()],
            view.focal_y().recip(),
        );
        if let Some(p) = preview {
            let r = p.rect;
            data.push(
                [
                    (r.min.x + r.max.x) as f32 * 0.5,
                    (r.min.y + r.max.y) as f32 * 0.5,
                    r.width() as f32 * 0.5,
                ],
                r.height() as f32 * 0.5,
            );
            data.push(p.inputs.base_color, p.inputs.roughness);
            data.push(p.light.map(|v| v * p.exposure), p.inputs.metallic);
            let program = view.preview_program.as_ref().map_or(0., |_| offset as f32);
            data.push([p.inputs.specular, program, 0.], 0.);
        }
        if draw_grid {
            let offset = view.grid_transform;
            let center = offset.map_or([0.; 3], |t| t.translation.map(|v| v as f32));
            let axes = if view.parallel {
                [view.right, view.up]
            } else {
                let basis = [[1., 0., 0.], [0., 1., 0.]];
                basis.map(|v| offset.map_or(v, |t| t.rotation.rotate(v)).map(|v| v as f32))
            };
            data.push(center, view.grid_size);
            data.push(axes[0], view.grid_interval);
            data.push(axes[1], if view.grid_power_of_two { 8. } else { 10. });
        }
        let mut ordered = Vec::new();
        let preview_start = if let Some(program) = view.preview_program.as_deref() {
            let start = offset;
            offset += program.scene_rows();
            if offset > 16_777_216 {
                return Err("Preview exceeds shader addressing".into());
            }
            ordered.push((start, program));
            start as f32
        } else {
            0.
        };
        data.push(
            [lights.len() as f32, sprite_base as f32, sky_rows as f32],
            (fog_rows + sh_rows) as f32,
        );
        let sky_begin = data.bytes().len() - 16;
        let sky_material = world
            .geometry
            .as_ref()
            .and_then(|scene| {
                scene
                    .components
                    .iter()
                    .flatten()
                    .filter_map(|c| c.resource())
                    .find(|m| m.sky_terms != 0)
            })
            .map(|m| m.sky_terms);
        let terms = sky_material.unwrap_or(3);
        let (ambient, sh) = if let Some(proxy) = &atmosphere {
            let result = state.atmosphere.update(proxy, view, terms, sky_light);
            if start == 0 {
                result.bind(layout);
            }
            data.append_rows(result.table);
            let translation = |owner: usize| {
                world
                    .partition
                    .as_ref()
                    .and_then(|p| p.transforms.get(owner))
                    .map(|t| t.translation)
                    .ok_or_else(|| format!("Missing sky transform for actor {owner}"))
            };
            let position = sky_light
                .map(|(light, _)| translation(light.owner))
                .transpose()
                .map_err(|e| format!("Resolve sky capture position: {e}"))?
                .unwrap_or_default();
            let component = translation(proxy.sky.owner)
                .map_err(|e| format!("Resolve atmosphere center: {e}"))?;

            proxy.upload_capture(
                data,
                sky_atmosphere::FSkyAtmosphereRenderContext {
                    component,
                    capture: position,
                    view,
                    second_light,
                    sky_material,
                },
            );
            let ambient = if second_light.is_some() {
                proxy.distant_sky_light(second_light)
            } else {
                result.ambient
            };
            (ambient, result.irradiance)
        } else {
            state.atmosphere = Default::default();
            ([0.; 3], ue_engine::sky_light::FSHVectorRGB3::default())
        };
        let view_end = data.bytes().len();
        let view_bytes =
            usize::from(atmosphere.is_some()) * FSkyAtmosphereSceneProxy::VIEW_ROWS * 16;
        let global_lighting = lumen_scene_rendering::FLumenGlobalLightingState {
            directional_light_color: lights
                .iter()
                .find(|light| {
                    light.visible
                        && light.affects_world
                        && light.intensity > 0.
                        && light.indirect_lighting_intensity > 0.
                })
                .map(|light| light.irradiance()),
            sky_light_color: sky_light.map(|(light, _)| light.radiance(1., [1.; 3])),
        };
        state.probes.begin(
            global_lighting,
            &data.bytes()[sky_begin..view_end - view_bytes],
        );
        if let Some((layer, z)) = fog {
            fog_rendering::FFogView {
                component: layer,
                height: z,
                camera_height: view.origin[2],
                capture_height: sky_light.map(|(_, height)| height),
                atmosphere: atmosphere.as_ref(),
                fallback: lights.iter().find(|l| l.affects_world && l.visible),
                secondary: second_light,
                ambient,
                light_factors: fog_lights,
                tracing,
            }
            .upload(data);
        }
        if sh_rows > 0 {
            let mut capture = [0.; 9];
            sky_parameters
                .bind(&mut capture, sky_parameters_base)
                .map_err(|e| format!("Bind Lumen card tracing uniforms: {e}"))?;
            if let Some((light, _)) = sky_light
                && terms & 1 != 0
                && atmosphere.is_some()
            {
                capture[..3].copy_from_slice(&light.radiance(1., [1.; 3]));
                capture[3..6].copy_from_slice(&light.lower_color);
                capture[6] = f32::from(light.lower_solid);
            }
            for (rgb, channel) in sh.coefficients.into_iter().zip(capture) {
                data.push(rgb, channel);
            }
        }
        state.probes.append_sky(&data.bytes()[view_end..]);
        for [r, g, b, a] in film {
            data.push([r, g, b], a);
        }
        let rect = view.rect;
        let half = [rect.width() as f32 * 0.5, rect.height() as f32 * 0.5];
        let radius = half[0].hypot(half[1]).max(1.);
        let scale =
            view.post_process.vignette_intensity.max(0.) * std::f32::consts::SQRT_2 / radius;
        data.push(
            [
                rect.min.x as f32 + half[0],
                rect.min.y as f32 + half[1],
                scale,
            ],
            local_mask_base as f32,
        );
        data.push(
            [
                exposure,
                response.expand_gamut.max(0.),
                response.blue_correction.clamp(0., 1.),
            ],
            local.len() as f32,
        );

        let mut directional = cascades.iter().enumerate().peekable();
        for (index, light) in lights.iter().enumerate() {
            let address = directional
                .peek()
                .filter(|(_, face)| face.light == index)
                .map_or(
                    f32::from(
                        light.cast_shadows
                            && light.shadow_amount > 0.
                            && light.dynamic_shadow_cascades > 0,
                    ),
                    |(slot, _)| (cascade_base + 7 * slot) as f32,
                );
            data.push(light.direction, address);
            while directional
                .next_if(|(_, face)| face.light == index)
                .is_some()
            {}
            let mut energy = light.irradiance();
            if let Some(proxy) = &atmosphere
                && (std::ptr::eq(proxy.sun, light)
                    || second_light.is_some_and(|sun| std::ptr::eq(sun, light)))
            {
                for (channel, t) in energy.iter_mut().zip(proxy.prepare_sun_light_proxy(light)) {
                    *channel *= t;
                }
            }
            if let Some(gather) = card_lights.as_deref_mut()
                && light.visible
                && light.affects_world
            {
                gather.directional(
                    light.direction,
                    energy,
                    light.indirect_lighting_intensity,
                    light.cast_shadows,
                    light.source_angle,
                );
            }
            data.push(energy, light.indirect_lighting_intensity.max(0.));
        }
        if directional.next().is_some() {
            return Err("Unbound directional cascade".into());
        }
        let mut programs = std::collections::BTreeMap::new();
        let mut register_program =
            |program: &'a ue_engine::material_compiler::FMaterialProgram| -> Result<usize, String> {
                let key = std::ptr::from_ref(program);
                if let Some(&start) = programs.get(&key) {
                    return Ok(start);
                }
                let start = offset;
                offset += program.scene_rows();
                if offset > 16_777_216 {
                    return Err("Material upload exceeds shader addressing".into());
                }
                programs.insert(key, start);
                ordered.push((start, program));
                Ok(start)
            };
        if view.surface_override.is_none() {
            for &(_, _, batch, _) in &draws {
                if let Some(program) = batch.and_then(|b| b.resource()?.program.as_deref()) {
                    register_program(program)?;
                }
            }
        }
        let light_function = |light: &light_rendering::FLocalLightSceneProxy| -> Option<&'a ue_engine::material_compiler::FMaterialProgram> {
            let partition = world.partition.as_ref()?;
            let component = partition.local_lights.get(light.component?)?;
            let path = component.light_function_material.as_deref()?;
            partition.light_functions.get(path).map(std::sync::Arc::as_ref)
        };
        for light in local {
            if let Some(program) = light_function(light) {
                register_program(program)?;
            }
        }
        let local_base = data.bytes().len() / 16;
        let mut faces = local_faces.iter().enumerate().peekable();
        for (index, light) in local.iter().enumerate() {
            let address = faces
                .peek()
                .filter(|(_, face)| face.light == index)
                .map(|(slot, _)| shadow_base + slot * 5);
            let lf_addr =
                light_function(light).and_then(|p| programs.get(&std::ptr::from_ref(p)).copied());
            light.upload(data, address, lf_addr);
            while faces.next_if(|(_, face)| face.light == index).is_some() {}
        }
        if faces.next().is_some() {
            return Err("Shadow projection references an unavailable local light".into());
        }
        if let Some(gather) = card_lights {
            gather.gather_local(local_base, local);
        }
        let mesh_rows = draws
            .iter()
            .filter_map(|(_, _, batch, _)| batch.map(|b| b.layout().0))
            .sum();
        let texture_base = offset;
        let pool =
            texture_streaming::FTextureStreamingManager::prepare(&ordered, offset, mesh_rows)
                .map_err(|e| format!("Plan resident texture levels: {e}"))?;
        offset = pool.end();
        let (unique, shared, evicted) = pool.stats();
        timings.resident_textures += unique;
        timings.shared_textures += shared;
        timings.evicted_mips += evicted;
        for (&(i, _, batch, _), actor) in draws.iter().zip(&candidates) {
            data.push(actor.location, f32::from(view.is_selected(i)));
            data.push(actor.size.map(|v| v * 0.5), f32::from_bits(root));
            let (rows, stride) = batch.map_or((0, 3), |b| b.layout());
            let first = u32::try_from(offset).map_err(|e| format!("Geometry start: {e}"))?;
            let length = u32::try_from(rows).map_err(|e| format!("Geometry size: {e}"))?;
            data.push_geometry(first, length, stride as u32, view.mesh_edges);
            let resource = batch.and_then(|b| b.resource());
            if let Some(m) = view.surface_override.or_else(|| resource.map(|r| r.inputs)) {
                let address = if view.surface_override.is_some() {
                    preview_start
                } else if let Some(program) = resource.and_then(|r| r.program.as_deref()) {
                    *programs
                        .get(&std::ptr::from_ref(program))
                        .ok_or("Missing compiled material address")? as f32
                } else {
                    0.
                };
                data.push(m.base_color, m.roughness);
                // Reserve zero for missing surfaces and bias the saturated reflectance control.
                data.push(
                    [m.metallic, address, view.buffer as u32 as f32],
                    1. + m.specular.clamp(0., 1.),
                );
            } else {
                data.push([0.; 3], 0.);
                data.push([0., 0., view.buffer as u32 as f32], 0.);
            }
            offset += rows;
        }
        bins.upload(data);
        light_masks.upload(data);
        if sh_rows > 0 {
            sky_parameters.upload(data);
        }

        for shadow in local_faces {
            let [x, y, resolution] = shadow.rect;
            data.push(shadow.axes[0], shadow.scale);
            data.push(shadow.axes[1], shadow.near);
            data.push(shadow.axes[2], resolution as f32);
            data.push([x as f32, y as f32, 0.], 0.);
            let [bias, slope, sharpen, fade] = local[shadow.light].filter(resolution, shadow.near);
            data.push([bias, slope, sharpen], fade);
        }

        for face in cascades {
            let split = face.cascade.ok_or("Missing cascade split")?;
            let [x, y, size] = face.rect;
            data.push(face.axes[0], face.scale);
            data.push(face.axes[1], split.depth_span.recip());
            data.push(face.axes[2], size as f32);
            data.push([x as f32, y as f32, split.split_near], split.count as f32);
            data.push([split.bias, split.slope, split.sharpen], split.amount);
            data.push([split.fade_start, split.split_far, 0.], 0.);

            data.push(face.origin, 0.);
        }
        ray_scene.upload(data);
        if fog.is_some_and(|(layer, _)| layer.volumetric) {
            volumetric_fog_voxelization::FVolumeMeshBatch::upload(&volumes, data);
            let mut values = lights
                .iter()
                .map(|l| l.volumetric_scattering_intensity)
                .chain(local.iter().map(|l| l.scattering));
            while let Some(a) = values.next() {
                data.push(
                    [
                        a,
                        values.next().unwrap_or_default(),
                        values.next().unwrap_or_default(),
                    ],
                    values.next().unwrap_or_default(),
                );
            }
        }
        let end = sprites
            .upload(data, offset)
            .map_err(|e| format!("Pack editor primitives: {e}"))?;
        let code_begin = data.bytes().len();
        for (start, program) in ordered {
            let count = program.instructions.len();
            let layout = program
                .registers()
                .map_err(|e| format!("Scene material at {start}: {e}"))?;
            let outputs = layout.outputs(program);
            let compiled = if let Some(shader) = material {
                FMaterialShader::translate(program)
                    .map_err(|e| format!("Match scene material: {e}"))?
                    == *shader
            } else {
                false
            };
            data.push(
                [count as f32, outputs as f32, texture_base as f32],
                layout.flags(program, compiled) as f32,
            );
            pool.upload_code(data, program, &layout, clock)
                .map_err(|e| format!("Program at {start}: {e}"))?;
        }
        state.probes.materials(&data.bytes()[code_begin..]);
        layout
            .parameters(data)
            .map_err(|e| format!("View constants: {e}"))?;
        pool.upload(layout)
            .map_err(|e| format!("View textures: {e}"))?;
        let inline = start == 0 && view.post_process.lumen_hardware_ray_tracing;
        if inline {
            layout.ray_tracing_pre_view_translation = view.origin.map(|axis| -axis);
        }

        let mut previous_masks = None;
        for (primitive, (_, _, batch, cast_shadow)) in draws.into_iter().enumerate() {
            if let Some(section) = batch
                && !section.is_empty()
            {
                let text_shadow = section.text_ray_shadow();
                if inline
                    && (hardware.text_meshes || text_shadow.is_none())
                    && !ray_culling.should_cull_batch(section)
                {
                    let cast_shadow = text_shadow.unwrap_or(cast_shadow);
                    use lumen_hardware_ray_tracing_materials::FHitGroupRootConstants;
                    let surface = section.resource();
                    let blend = surface
                        .and_then(|m| m.program.as_ref())
                        .map(|p| p.blend)
                        .unwrap_or_default();
                    let binding = FHitGroupRootConstants::from_section(
                        primitive,
                        blend,
                        surface.is_some_and(|m| m.two_sided),
                        cast_shadow && surface.is_none_or(|m| m.cast_ray_traced_shadows),
                        section.is_transient(),
                    )
                    .map_err(|e| format!("Bind ray tracing section {primitive}: {e}"))?;
                    let scene_base = state
                        .surface_cache
                        .as_ref()
                        .map(|scene| scene.scene_instance_base(primitive))
                        .transpose()
                        .map_err(|e| format!("Resolve hardware draw {primitive}: {e}"))?
                        .unwrap_or(rhi::FRayTracingSceneInstanceId::INVALID);
                    let page = ray_tracing_instance_mask::text_instance(section);
                    let scene_base = if page.is_some() {
                        rhi::FRayTracingSceneInstanceId::INVALID
                    } else {
                        scene_base
                    };
                    let id = (section.mesh.render_id(), scene_base);
                    let (_, masks, instances) = if let Some((mask, instance)) = page {
                        (
                            id,
                            std::sync::Arc::<[_]>::from([mask]),
                            Some(std::sync::Arc::<[_]>::from([instance])),
                        )
                    } else {
                        previous_masks
                            .take()
                            .filter(|(key, _, _)| *key == id)
                            .unwrap_or_else(|| {
                                (
                                    id,
                                    ray_tracing_instance_mask::instance_masks(
                                        section,
                                        view.surface_override.is_some(),
                                        &ray_culling,
                                        hardware,
                                        view.origin.map(f64::from),
                                    ),
                                    ray_tracing_instance_mask::geometry_instances(section),
                                )
                            })
                    };
                    layout.ray_geometry.push(rhi::FRHIRayTracingGeometry {
                        scene_base,
                        dynamic: ray_tracing_instance_mask::dynamic_geometry(
                            section,
                            &masks,
                            clock,
                            view.origin,
                            [view.right, view.up, view.forward],
                        )
                        .map_err(|e| format!("Prepare dynamic ray draw {primitive}: {e}"))?,
                        local: instances
                            .as_ref()
                            .map(|instances| rhi::FRayTracingGeometrySource {
                                standalone: page.is_some(),
                                instances: std::sync::Arc::clone(instances),
                                face_order: section.ray_tracing_face_order(),
                            }),
                        instance_masks: std::sync::Arc::clone(&masks),
                        source: section.geometry(),
                        user_data: binding.user_data(),
                        stride: section.layout().1,
                    });
                    if page.is_none() {
                        previous_masks = Some((id, masks, instances));
                    }
                }
                layout
                    .geometry(section.geometry())
                    .map_err(|e| format!("Draw geometry: {e}"))?;
            }
        }
        sprites
            .bind(layout)
            .map_err(|e| format!("Bind editor primitives: {e}"))?;
        if layout.byte_count() - start != end * 16 {
            return Err(format!(
                "Packed scene size does not match {end} shader rows"
            ));
        }
        Ok(())
    }

    /// Allow emissive opaque geometry to drive screen probes with all light actors disabled.
    fn visible_emission(view: &FSceneView, world: &UWorld) -> bool {
        if view.surface_override.is_some() {
            return false;
        }
        let Some(scene) = &world.geometry else {
            return false;
        };
        scene.components.iter().enumerate().any(|(i, mesh)| {
            let Some(mesh) = mesh else {
                return false;
            };
            world.actors.get(i).is_some_and(|a| a.visible)
                && !view.hidden(world, i)
                && mesh.batches(false).filter(|b| !b.is_empty()).any(|batch| {
                    let Some(program) = batch.resource().and_then(|r| r.program.as_ref()) else {
                        return false;
                    };
                    use ue_engine::material_compiler::EBlendMode;
                    program.emissive_output.is_some()
                        && matches!(
                            program.blend,
                            EBlendMode::Opaque | EBlendMode::Masked { .. }
                        )
                })
        })
    }

    /// Bind the scene, UI layer and fullscreen vertex factory for presentation.
    pub fn render(
        &mut self,
        view: &FSceneView,
        world: &UWorld,
        size: (u32, u32),
        slate: &[u8],
        capture: bool,
    ) -> Result<Option<Vec<u8>>, String> {
        self.render_timed(
            std::slice::from_ref(view),
            world,
            size,
            slate,
            capture,
            &mut FRenderTimings::default(),
        )
        .map_err(|e| format!("Present scene: {e}"))
    }

    /// Separate CPU parameter generation from the synchronous RHI submission and readback.
    pub fn render_timed(
        &mut self,
        views: &[FSceneView],
        world: &UWorld,
        size: (u32, u32),
        slate: &[u8],
        capture: bool,
        timings: &mut FRenderTimings,
    ) -> Result<Option<Vec<u8>>, String> {
        let begin = std::time::Instant::now();
        let (width, height) = size;
        timings.gbuffer_triangles = 0;
        timings.gbuffer_vertices = 0;
        timings.raster_triangles = 0;
        timings.raster_draws = 0;
        timings.translucent_triangles = 0;
        timings.particle_triangles = 0;
        timings.dynamic_triangles = 0;
        timings.card_fallback_triangles = 0;
        timings.deferred = false;
        timings.base_pass_fallback = None;
        timings.local_lights = 0;
        timings.local_light_pairs = 0;
        timings.shadow_faces = 0;
        timings.shadow_triangles = 0;
        timings.gbuffer_views = 0;
        timings.culled_primitives = 0;
        timings.reused_culling = 0;
        timings.rejected_tiles = 0;
        timings.resident_textures = 0;
        timings.shared_textures = 0;
        timings.evicted_mips = 0;
        self.states
            .resize_with(views.len(), FSceneViewState::default);
        let Some((view, others)) = views.split_first() else {
            let (pixels, remainder) = slate.as_chunks::<4>();
            if !remainder.is_empty() || !pixels.iter().all(|p| p[3] == 255) {
                return Err("A transparent Slate layer requires a scene view".into());
            }
            // Opaque Slate reads only the output stride from the scene header.
            let mut header = FShaderParameters::default();
            for _ in 0..4 {
                header.push([0.; 3], 0.);
            }
            header.push([0., 0., width as f32], 0.);
            timings.scene = begin.elapsed();
            timings.scene_bytes = header.bytes().len();
            let mut layout = rhi::FRHISceneLayout::default();
            layout
                .parameters(&header)
                .map_err(|e| format!("Slate view layout: {e}"))?;
            let submit = std::time::Instant::now();
            let result = self
                .backend
                .draw(FRHIFrame {
                    build_scene_graph,
                    width,
                    height,
                    preintegrated_gf: None,
                    ggx_ltc_mat: None,
                    ggx_ltc_amp: None,
                    ies_atlas: None,
                    color_grading_lut: None,
                    bloom_dirt_mask: None,
                    lens_flare_bokeh: None,
                    ambient_cubemaps: &[],
                    post_process_materials: &[],
                    blue_noise: None,
                    screen_probes: false,
                    probe_history: None,
                    view_frame_index: 0,
                    state_prev_view_info_is_read_only: true,
                    prev_transforms_reset: true,
                    probe_resolution: Default::default(),
                    radiance_cache: Default::default(),
                    radiance_probe_budget: 0,
                    probe_filter: Default::default(),
                    reflections: None,
                    eye_adaptation: None,
                    fog: None,
                    primary_view: None,
                    additional_views: &[],
                    wireframes: &[],
                    base_pass: None,
                    scene: header.bytes(),
                    layout: &layout,
                    slate,
                    vertices: FVertexFactory::fullscreen(),
                    capture,
                })
                .map_err(|e| format!("Present Slate window: {e}"))?;
            timings.submission = submit.elapsed();
            return Ok(result);
        };
        let hardware = self.hardware_visualization && self.backend.supports_base_pass();
        let real_time = self.start.elapsed().as_secs_f32();
        let clock = [self.game_time.unwrap_or(real_time), real_time];
        let display_view = view;
        let raster = hardware
            .then(|| display_view.primary_projection())
            .flatten();
        let candidate = raster.as_ref().unwrap_or(display_view);
        let (ies_atlas, ies_indices) = if let Some(partition) = world.partition.as_ref() {
            system_textures::FSystemTextures::build_ies_atlas(&partition.ies_profiles)
                .map_err(|e| format!("Build IES profile atlas: {e}"))?
        } else {
            (None, Default::default())
        };
        let local = light_rendering::FLocalLightSceneProxy::collect(world, candidate, &ies_indices)
            .map_err(|e| format!("Primary scene lights: {e}"))?;
        self.mesh_pass.begin();
        let mut base_pass = if hardware {
            base_pass::opaque(
                candidate,
                world,
                clock,
                &mut self.mesh_pass,
                timings,
                true,
                &local,
            )
            .map_err(|e| format!("Collect GBuffer primitives: {e}"))?
        } else {
            None
        };
        let deferred = base_pass
            .as_ref()
            .is_some_and(|pass| matches!(pass.channel, rhi::EGBufferChannel::Deferred));
        let view = if deferred { candidate } else { display_view };
        timings.deferred = deferred;
        timings.gbuffer_views = usize::from(base_pass.is_some());
        timings.gbuffer_vertices = base_pass.as_ref().map_or(0, |p| {
            p.geometry.vertices.len()
                + p.dynamic_geometry
                    .as_ref()
                    .map_or(0, |d| d.geometry.vertices.len())
        });
        timings.gbuffer_triangles = base_pass.as_ref().map_or(0, |p| {
            p.geometry.indices.len() / 3 + timings.dynamic_triangles
                - timings.translucent_triangles
                - timings.card_fallback_triangles
        });
        let mut card_lights = lumen_scene_direct_lighting::FLumenDirectLightingTaskData::default();
        self.upload.reset();
        let mut layout = rhi::FRHISceneLayout::default();
        Self::parameters(
            (&mut self.upload, &mut layout),
            self.material.as_ref(),
            &mut self.states[0],
            timings,
            FViewInputs {
                tracing: self.quality.lumen_tracing,
                surface_cache: self.quality.surface_cache,
                hardware: self.quality.hardware_ray_tracing,
                view,
                opaque: base_pass.is_some() && !deferred,
                clock,
                capture_sections: base_pass
                    .as_ref()
                    .map_or(&[], |pass| pass.sections.as_slice()),
                shadows: base_pass
                    .as_ref()
                    .map_or(&[][..], |pass| &pass.shadows.projections),
                local: &local,
                card_lights: (deferred && view.post_process.lumen_hardware_ray_tracing)
                    .then_some(&mut card_lights),
            },
            world,
            size,
        )
        .map_err(|e| format!("Scene upload preparation failed: {e}"))?;
        if deferred
            && view.post_process.lumen_hardware_ray_tracing
            && let Some(pass) = &mut base_pass
            && let Some(cache) = &self.states[0].surface_cache
        {
            // Append variable-size cache data after immutable geometry so page growth cannot relocate material inputs.
            let base = layout.byte_count() / 16;
            if cache.row_count() != 0 {
                cache
                    .upload(&mut self.upload)
                    .map_err(|e| format!("Upload Lumen mesh cards: {e}"))?;
                layout
                    .parameters(&self.upload)
                    .map_err(|e| format!("Append Lumen card ranges: {e}"))?;
            }
            pass.card_capture = cache
                .capture(pass, base, view.post_process.lumen_diffuse_color_boost)
                .map_err(|e| format!("Build card page draws: {e}"))?;
            if cache.row_count() != 0 {
                pass.card_capture.direct_light_slots = card_lights.dispatch_slots();
                pass.card_capture.direct_lights = card_lights
                    .upload(&mut self.upload, layout.byte_count() / 16)
                    .map_err(|e| format!("Pack card light table: {e}"))?;
                layout
                    .parameters(&self.upload)
                    .map_err(|e| format!("Append card light table: {e}"))?;
            }
        }
        let mut additional_views = Vec::with_capacity(others.len());
        for (other, state) in others.iter().zip(&mut self.states[1..]) {
            let r = other.rect;
            let scene_offset = layout.byte_count();
            let secondary =
                light_rendering::FLocalLightSceneProxy::collect(world, other, &ies_indices)
                    .map_err(|e| format!("Secondary lights at {r:?}: {e}"))?;
            let pane = if hardware {
                base_pass::opaque(
                    other,
                    world,
                    clock,
                    &mut self.mesh_pass,
                    timings,
                    false,
                    &secondary,
                )
                .map_err(|e| format!("Secondary GBuffer at {r:?}: {e}"))?
            } else {
                None
            };
            if let Some(pass) = &pane {
                timings.gbuffer_views += 1;
                timings.gbuffer_triangles += pass.geometry.indices.len() / 3;
                timings.gbuffer_vertices += pass.geometry.vertices.len();
            }
            Self::parameters(
                (&mut self.upload, &mut layout),
                self.material.as_ref(),
                state,
                timings,
                FViewInputs {
                    tracing: self.quality.lumen_tracing,
                    hardware: self.quality.hardware_ray_tracing,
                    surface_cache: self.quality.surface_cache,
                    view: other,
                    opaque: pane.is_some(),
                    capture_sections: &[],
                    clock,
                    shadows: &[],
                    local: &secondary,
                    card_lights: None,
                },
                world,
                size,
            )
            .map_err(|e| format!("Prepare secondary scene at {r:?}: {e}"))?;
            additional_views.push(rhi::FRHIView {
                base_pass: pane,
                scissor: [r.min.x, r.min.y, r.max.x, r.max.y],
                scene_offset,
            });
        }
        let wireframes = base_pass::wireframes(views, world)
            .map_err(|e| format!("Prepare wireframe panes: {e}"))?;
        let bytes = self.upload.bytes();
        timings.scene = begin.elapsed();
        timings.scene_bytes = layout.byte_count();
        let probes = self.quality.diffuse_indirect
            && view.post_process.lumen_gi
            && !view.parallel
            && matches!(
                view.mode,
                ue_engine::EViewModeIndex::Lit | ue_engine::EViewModeIndex::LightingOnly
            )
            && (Self::visible_emission(view, world)
                || world.partition.as_ref().is_some_and(|p| {
                    p.sky_lights.iter().any(|s| {
                        s.visible
                            && !view.hidden(world, s.owner)
                            && s.affects_world
                            && s.captured_scene
                    }) || p.local_lights.iter().any(|l| {
                        l.visible
                            && l.affects_world
                            && !view.hidden(world, l.owner)
                            && l.indirect_lighting_intensity > 0.
                            && l.radiance() != [0.; 3]
                    }) || p.lights.iter().any(|l| {
                        l.visible
                            && !view.hidden(world, l.owner)
                            && l.affects_world
                            && l.intensity > 0.
                            && l.indirect_lighting_intensity > 0.
                    })
                }));
        let traversal = lumen_hardware_ray_tracing_materials::traversal_settings(
            self.quality.hardware_ray_tracing,
        );
        let reflections = lumen_reflections::parameters(
            view,
            deferred,
            traversal,
            self.quality.surface_cache.scene_view,
        );
        let wants_history =
            probes || reflections.is_some_and(|pass| pass.world_trace_distance > 0.);
        let view_frame_index = self.states[0].next_frame_index(view);
        let prev_transforms_reset = self.states[0].prev_transforms_reset(view, real_time);
        let prev_view_info = self.states[0].prev_frame_view_info;
        let history = &mut self.states[0].probes;
        let clipmap_extent = self.quality.clipmap_world_extent();
        let radiance_cache_history = history.radiance_cache_history(view, clipmap_extent);
        if prev_transforms_reset && !view.state_prev_view_info_is_read_only {
            history.invalidate();
        }
        let probe_history = history
            .update(
                view,
                base_pass.as_ref().filter(|_| deferred && wants_history),
            )
            .filter(|_| !prev_transforms_reset);
        let mut eye_adaptation = eye_adaptation::parameters(view, deferred, self.quality);
        if let Some(settings) = &mut eye_adaptation {
            settings.force_target |= prev_transforms_reset;
            let mb = &view.post_process;
            if view.realtime_update && mb.motion_blur_amount > 0.001 && mb.motion_blur_max > 0.001 {
                let prev = prev_view_info;
                let valid_history = !prev_transforms_reset && prev.is_some();
                let (clip_to_prev_clip, time_scale) =
                    if let Some(prev) = prev.filter(|_| valid_history) {
                        let delta = (real_time - prev.last_render_time).clamp(1e-4, 1.0);
                        let target_dt = if mb.motion_blur_target_fps > 0 {
                            1.0 / mb.motion_blur_target_fps as f32
                        } else {
                            delta
                        };
                        (
                            view.history_projection()
                                .clip_to_prev_clip(&prev.matrices, view.origin_offset_this_frame),
                            target_dt / delta,
                        )
                    } else {
                        (
                            [
                                [1., 0., 0., 0.],
                                [0., 1., 0., 0.],
                                [0., 0., 1., 0.],
                                [0., 0., 0., 1.],
                            ],
                            1.,
                        )
                    };
                settings.motion_blur = Some(rhi::FRHIMotionBlurParameters {
                    amount: mb.motion_blur_amount,
                    max: mb.motion_blur_max,
                    target_fps: mb.motion_blur_target_fps,
                    per_object_size: mb.motion_blur_per_object_size,
                    time_scale,
                    clip_to_prev_clip,
                    valid_history,
                });
            }
        }
        let lit_deferred = deferred && view.mode == ue_engine::EViewModeIndex::Lit;
        let ambient_cubemaps: Vec<_> = if lit_deferred {
            view.post_process
                .contributing_cubemaps
                .iter()
                .map(|entry| rhi::FRHIPostProcessCube {
                    digest: entry.texture.digest,
                    size: entry.texture.size,
                    mips: &entry.texture.mips,
                    color: entry.color,
                })
                .collect()
        } else {
            Vec::new()
        };
        let mut post_process_materials = Vec::new();
        if lit_deferred {
            let primary_extent = display_view.primary_extent();
            for blendable in &view.post_process.weighted_blendables {
                if let Some(mut shader) = self
                    .mesh_pass
                    .post_process_material(&blendable.program)
                    .map_err(|e| format!("Compile blendable material: {e}"))?
                {
                    base_pass::push_post_process_tail_uniforms(&mut shader, view, primary_extent);
                    post_process_materials.push(rhi::FRHIPostProcessMaterialDraw {
                        weight: blendable.weight,
                        shader,
                    });
                }
            }
        }
        let fog = eye_adaptation.and(base_pass.as_ref()).and_then(|pass| {
            let [w, h] = display_view.primary_extent();
            volumetric_fog::parameters(
                world,
                view,
                [w, h],
                pass.transform[3][2],
                self.quality.volumetric_fog,
            )
        });
        let needs_system_textures =
            base_pass.is_some() || additional_views.iter().any(|view| view.base_pass.is_some());
        let submit = std::time::Instant::now();
        let result = self
            .backend
            .draw(FRHIFrame {
                build_scene_graph,
                width,
                height,
                blue_noise: if needs_system_textures {
                    blue_noise::vector_texture().map_err(|e| format!("Prepare view noise: {e}"))?
                } else {
                    None
                },
                preintegrated_gf: needs_system_textures
                    .then(system_textures::FSystemTextures::preintegrated_gf),
                ggx_ltc_mat: if needs_system_textures {
                    system_textures::FSystemTextures::ggx_ltc_mat()
                        .map_err(|e| format!("Prepare LTC matrix: {e}"))?
                } else {
                    None
                },
                ggx_ltc_amp: if needs_system_textures {
                    system_textures::FSystemTextures::ggx_ltc_amp()
                        .map_err(|e| format!("Prepare LTC amplitude: {e}"))?
                } else {
                    None
                },
                ies_atlas: needs_system_textures
                    .then_some(ies_atlas.as_ref())
                    .flatten(),
                color_grading_lut: eye_adaptation
                    .and_then(|p| {
                        p.color_grading_lut
                            .and(view.post_process.color_grading_lut.as_ref())
                    })
                    .map(|t| rhi::FRHIPostProcessTexture {
                        digest: t.digest,
                        extent: t.extent,
                        srgb: t.srgb,
                        rgba: &t.rgba,
                    }),
                bloom_dirt_mask: eye_adaptation
                    .and_then(|p| {
                        p.bloom_dirt_mask
                            .and(view.post_process.bloom_dirt_mask.as_ref())
                    })
                    .map(|t| rhi::FRHIPostProcessTexture {
                        digest: t.digest,
                        extent: t.extent,
                        srgb: t.srgb,
                        rgba: &t.rgba,
                    }),
                lens_flare_bokeh: eye_adaptation
                    .and_then(|p| {
                        p.lens_flares
                            .and_then(|lf| lf.bokeh_shape)
                            .and(view.post_process.lens_flare_bokeh_shape.as_ref())
                    })
                    .map(|t| rhi::FRHIPostProcessTexture {
                        digest: t.digest,
                        extent: t.extent,
                        srgb: t.srgb,
                        rgba: &t.rgba,
                    }),
                ambient_cubemaps: &ambient_cubemaps,
                post_process_materials: &post_process_materials,
                screen_probes: probes,
                probe_history,
                view_frame_index,
                state_prev_view_info_is_read_only: view.state_prev_view_info_is_read_only,
                prev_transforms_reset,
                probe_resolution: lumen_screen_probe_gather::resolution(
                    view,
                    self.quality,
                    display_view.primary_extent(),
                ),
                probe_filter: {
                    let gather = self.quality.gather;
                    let speed = view.post_process.lumen_final_gather_lighting_update_speed;
                    let history_frames = gather.history_frames(speed);
                    let repair = gather.history_fix(history_frames);
                    let [slices, steps, fraction, power] = gather.horizon();
                    let [motion, limit, scale] = gather.temporal();
                    let [duration, pairs, radius, depth] = repair.unwrap_or_default();
                    let temporal = f32::from(u8::from(gather.temporal_ao()));
                    let clamp = f32::from(u8::from(gather.fast_clamp()));
                    let trace =
                        gather.screen_tracing(view.post_process.lumen_final_gather_screen_traces);
                    rhi::FRHIProbeFilter {
                        screen_trace: lumen_screen_probe_gather::screen_trace_parameters(trace),
                        stochastic: self.quality.stochastic_interpolation,

                        history_fix: self.quality.history_fix && repair.is_some(),
                        history_frames,
                        spatial_constants: gather.spatial_filter().map(f32::to_bits),
                        rough_specular_constants: gather
                            .rough_specular(view.post_process.lumen_reflections.foliage_roughness),
                        occlusion_constants: gather
                            .occlusion(view.post_process.lumen_ambient_occlusion_intensity)
                            .map(f32::to_bits),
                        horizon_constants: [
                            slices,
                            steps,
                            fraction,
                            power,
                            gather.max_albedo(),
                            0.,
                        ]
                        .map(f32::to_bits),
                        history_distance: gather.distance_thresholds().map(f32::to_bits),
                        reprojection_constants: [
                            motion,
                            limit,
                            scale,
                            temporal,
                            clamp,
                            gather.normal_threshold().unwrap_or(-2.),
                        ]
                        .map(f32::to_bits),
                        repair_constants: [duration, pairs, radius, depth, temporal, 0.]
                            .map(f32::to_bits),
                    }
                },
                radiance_cache: rhi::FRHIRadianceCacheParameters {
                    traversal,
                    keep_frames: self.quality.keep_cached_probes,
                    history: radiance_cache_history,
                    clipmaps: rhi::FRHIRadianceCacheHistory::translated_clipmaps(
                        view.origin.map(f64::from),
                        clipmap_extent,
                    ),
                    reprojection_radius_scale: self.quality.reprojection_radius_scale(),
                    force_full_update: self.quality.radiance_cache_force_full_update,
                    temporary_atlas_downsample_factor: self
                        .quality
                        .temporary_atlas_downsample_factor,
                    downsample_distance: self.quality.radiance_cache_downsample_distance(),
                    uniform_trace_tile_level: self.quality.uniform_trace_tile_level(),
                    spatial_filter: self.quality.spatial_filter_probes,
                    max_hit_angle: self.quality.spatial_filter_max_radiance_hit_angle(),
                    new_data_weight: self.quality.radiance_cache_new_data_weight(),
                },
                radiance_probe_budget: self
                    .quality
                    .probe_budget(view.post_process.lumen_final_gather_lighting_update_speed),
                reflections,
                eye_adaptation,
                fog,
                primary_view: {
                    let [x, y] = display_view.primary_extent();
                    let r = display_view.rect;
                    let (w, h) = (r.width() as u32, r.height() as u32);
                    ((base_pass.is_none() || deferred)
                        && view.mode != ue_engine::EViewModeIndex::BrushWireframe
                        && x > 0
                        && y > 0
                        && (deferred || probes || (x, y) != (w, h)))
                        .then_some([r.min.x as u32, r.min.y as u32, w, h, x, y])
                },
                additional_views: &additional_views,
                wireframes: &wireframes,
                base_pass: base_pass.as_ref(),
                scene: bytes,
                layout: &layout,
                slate,
                vertices: FVertexFactory::fullscreen(),
                capture,
            })
            .map_err(|e| {
                history.invalidate();
                format!("Scene pass failed: {e}")
            })?;
        timings.submission = submit.elapsed();
        self.states[0].commit_view(view, real_time);
        Ok(result)
    }
}
