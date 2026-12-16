use crate::niagara_system_render_data::{
    ENiagaraFeatureLevel, FNiagaraPrimitiveViewRelevance, FNiagaraRenderSystemSnapshot,
    FNiagaraSimpleLight, FNiagaraSystemRenderData,
};
use hashbrown::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

/// CVar `fx.Niagara.ParallelGDME` default state matching `GParallelGDMEEnabled`.
static PARALLEL_GDME_ENABLED: AtomicBool = AtomicBool::new(true);

/// Set `fx.Niagara.ParallelGDME` flag.
pub fn set_parallel_gdme_enabled(enabled: bool) {
    PARALLEL_GDME_ENABLED.store(enabled, Ordering::Relaxed);
}

/// Read `fx.Niagara.ParallelGDME` flag.
pub fn is_parallel_gdme_enabled() -> bool {
    PARALLEL_GDME_ENABLED.load(Ordering::Relaxed)
}

/// Occlusion query mode matching UE `ENiagaraOcclusionQueryMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraOcclusionQueryMode {
    #[default]
    Default,
    AlwaysEnabled,
    AlwaysDisabled,
}

/// GPU compute tick stage matching `ENiagaraGpuComputeTickStage::Type`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraGpuComputeTickStage {
    #[default]
    PreInitViews,
    PostInitViews,
    PostOpaqueRender,
}

/// Streaming render asset info entry matching `FStreamingRenderAssetPrimitiveInfo`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNiagaraStreamableRenderAssetInfo {
    pub asset_id: u64,
    pub texel_factor: f32,
    pub packed_relative_box: u32,
}

/// Axis-aligned bounding box used for custom primitive uniform buffer keys.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNiagaraBoundsBox {
    pub min: [f32; 3],
    pub max: [f32; 3],
    pub is_valid: bool,
}

/// Proxy-wide dynamic settings passed with emitter dynamic data matching `FNiagaraSceneProxy::FDynamicData`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FNiagaraProxyDynamicData {
    pub lwc_render_tile: [f32; 3],
    pub use_cull_proxy: bool,
    pub lod_distance_override: f32,
}

impl Default for FNiagaraProxyDynamicData {
    /// Construct default proxy dynamic data with `LODDistanceOverride = -1.0`.
    fn default() -> Self {
        Self {
            lwc_render_tile: [0.0, 0.0, 0.0],
            use_cull_proxy: false,
            lod_distance_override: -1.0,
        }
    }
}

/// Construction descriptor matching `FNiagaraSceneProxyDesc`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraSceneProxyDesc {
    pub system_name: String,
    pub has_component: bool,
    pub component_materials: Vec<u64>,
    pub controller_materials: Vec<u64>,
    pub occlusion_query_mode: ENiagaraOcclusionQueryMode,
    pub gpu_compute_tick_stage: ENiagaraGpuComputeTickStage,
    pub feature_level: ENiagaraFeatureLevel,
    pub system_snapshot: Option<FNiagaraRenderSystemSnapshot>,
    pub streamable_render_assets: Option<Vec<FNiagaraStreamableRenderAssetInfo>>,
    pub render_custom_depth: bool,
    pub render_in_main_pass: bool,
    pub is_shown: bool,
    pub casts_shadow: bool,
    pub casts_volumetric_translucent_shadow: bool,
    pub draws_velocity: bool,
    pub lighting_channel_mask: u8,
    pub default_lighting_channel_mask: u8,
    pub has_custom_occlusion_bounds: bool,
    pub is_selected: bool,
}

impl FNiagaraSceneProxyDesc {
    /// Collect used material IDs matching `FNiagaraSceneProxyDesc::GetUsedMaterials`.
    pub fn get_used_materials(&self, out_materials: &mut Vec<u64>) {
        if self.has_component {
            out_materials.extend_from_slice(&self.component_materials);
        } else {
            out_materials.extend_from_slice(&self.controller_materials);
        }
    }
}

/// View context flags evaluated by `FNiagaraSceneProxy::GetViewRelevance` and `GetDynamicMeshElements`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FNiagaraSceneViewContext {
    pub feature_level: ENiagaraFeatureLevel,
    pub supports_niagara_rendering: bool,
    pub show_particles: bool,
    pub show_niagara_enabled: bool,
    pub show_bounds: bool,
    pub has_fx_system: bool,
    pub allow_gpu_particles: bool,
}

impl Default for FNiagaraSceneViewContext {
    /// Construct a default visible SM6 view context with particles and Niagara enabled.
    fn default() -> Self {
        Self {
            feature_level: ENiagaraFeatureLevel::SM6,
            supports_niagara_rendering: true,
            show_particles: true,
            show_niagara_enabled: true,
            show_bounds: false,
            has_fx_system: true,
            allow_gpu_particles: true,
        }
    }
}

/// Cached primitive uniform buffer entry matching `TUniformBuffer<FPrimitiveUniformShaderParameters>`.
#[derive(Clone, Debug, PartialEq)]
pub struct FNiagaraCustomUniformBuffer {
    pub key_hash: u32,
    pub local_to_world: [f32; 16],
    pub previous_local_to_world: [f32; 16],
    pub output_velocity: bool,
    pub instance_bounds: Option<FNiagaraBoundsBox>,
    pub custom_primitive_data: Vec<f32>,
    pub released: bool,
}

/// Result returned by `FNiagaraSceneProxy::get_dynamic_mesh_elements`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraGdmeResult {
    pub drawn_renderers: Vec<usize>,
    pub rendered_bounds_views: Vec<usize>,
    pub rendered_custom_occlusion_bounds_views: Vec<usize>,
}

/// Scene proxy for drawing Niagara particle simulations matching UE `FNiagaraSceneProxy`.
#[derive(Clone, Debug)]
pub struct FNiagaraSceneProxy {
    pub system_name: String,
    pub wireframe_color: [f32; 4],
    pub has_deformable_mesh: bool,
    pub supports_parallel_gdme: bool,
    pub supports_parallel_gdrti: bool,
    pub always_has_velocity: bool,
    pub is_heterogeneous_volume: bool,
    pub implements_streamable_asset_gathering: bool,
    pub render_data: Option<FNiagaraSystemRenderData>,
    pub local_to_world: [f32; 16],
    pub local_to_world_inverse: [f32; 16],
    pub dynamic_data: FNiagaraProxyDynamicData,
    pub occlusion_query_mode: ENiagaraOcclusionQueryMode,
    pub streamable_render_assets: Vec<FNiagaraStreamableRenderAssetInfo>,
    pub custom_uniform_buffers: HashMap<u32, FNiagaraCustomUniformBuffer>,
    pub custom_primitive_data: Vec<f32>,
    pub render_custom_depth: bool,
    pub render_in_main_pass: bool,
    pub is_shown: bool,
    pub casts_shadow: bool,
    pub casts_volumetric_translucent_shadow: bool,
    pub draws_velocity: bool,
    pub lighting_channel_mask: u8,
    pub default_lighting_channel_mask: u8,
    pub has_custom_occlusion_bounds: bool,
    pub is_selected: bool,
}

impl FNiagaraSceneProxy {
    /// Construct a scene proxy from a descriptor matching `FNiagaraSceneProxy(const FNiagaraSceneProxyDesc&)`.
    pub fn new(desc: &FNiagaraSceneProxyDesc) -> Self {
        let mut supports_parallel_gdme = is_parallel_gdme_enabled();
        let mut always_has_velocity = false;
        let mut is_heterogeneous_volume = false;
        let render_data = desc.system_snapshot.as_ref().map(|snap| {
            let rd = FNiagaraSystemRenderData::new(snap, desc.feature_level);
            always_has_velocity = rd.has_any_motion_blur_enabled();
            is_heterogeneous_volume = rd.has_any_heterogeneous_volumes_enabled();
            if desc.gpu_compute_tick_stage == ENiagaraGpuComputeTickStage::PostInitViews {
                supports_parallel_gdme = false;
            }
            rd
        });

        let (streamable_render_assets, implements_streamable_asset_gathering) =
            match &desc.streamable_render_assets {
                Some(assets) => (assets.clone(), true),
                None => (Vec::new(), false),
            };

        let identity = identity_matrix();
        Self {
            system_name: desc.system_name.clone(),
            wireframe_color: [3.0, 0.0, 0.0, 1.0],
            has_deformable_mesh: false,
            supports_parallel_gdme,
            supports_parallel_gdrti: false,
            always_has_velocity,
            is_heterogeneous_volume,
            implements_streamable_asset_gathering,
            render_data,
            local_to_world: identity,
            local_to_world_inverse: identity,
            dynamic_data: FNiagaraProxyDynamicData::default(),
            occlusion_query_mode: desc.occlusion_query_mode,
            streamable_render_assets,
            custom_uniform_buffers: HashMap::new(),
            custom_primitive_data: Vec::new(),
            render_custom_depth: desc.render_custom_depth,
            render_in_main_pass: desc.render_in_main_pass,
            is_shown: desc.is_shown,
            casts_shadow: desc.casts_shadow,
            casts_volumetric_translucent_shadow: desc.casts_volumetric_translucent_shadow,
            draws_velocity: desc.draws_velocity,
            lighting_channel_mask: desc.lighting_channel_mask,
            default_lighting_channel_mask: desc.default_lighting_channel_mask,
            has_custom_occlusion_bounds: desc.has_custom_occlusion_bounds,
            is_selected: desc.is_selected,
        }
    }

    /// Return immutable render data matching `GetSystemRenderData`.
    pub fn get_system_render_data(&self) -> Option<&FNiagaraSystemRenderData> {
        self.render_data.as_ref()
    }

    /// Return mutable render data matching `GetSystemRenderData`.
    pub fn get_system_render_data_mut(&mut self) -> Option<&mut FNiagaraSystemRenderData> {
        self.render_data.as_mut()
    }

    /// Free concurrent render state on the owned render data matching `DestroyRenderState_Concurrent`.
    pub fn destroy_render_state_concurrent(&mut self) {
        if let Some(rd) = &mut self.render_data {
            rd.destroy_render_state_concurrent();
        }
    }

    /// Forward GT rendering toggle to render data matching `SetRenderingEnabled_GT`.
    pub fn set_rendering_enabled_gt(&mut self, enabled: bool) {
        if let Some(rd) = &mut self.render_data {
            rd.set_rendering_enabled_gt(enabled);
        }
    }

    /// Create render-thread resources on render data matching `CreateRenderThreadResources`.
    pub fn create_render_thread_resources(&mut self) {
        if let Some(rd) = &mut self.render_data {
            rd.create_render_thread_resources();
        }
    }

    /// Release render-thread resources and empty custom uniform buffers matching `ReleaseRenderThreadResources`.
    pub fn release_render_thread_resources(&mut self) {
        if let Some(rd) = &mut self.render_data {
            rd.release_render_thread_resources();
        }
        self.release_uniform_buffers(true);
    }

    /// Update transform, recompute inverse, and flush cached uniform buffers matching `OnTransformChanged`.
    pub fn on_transform_changed(&mut self, new_local_to_world: [f32; 16]) {
        self.local_to_world = new_local_to_world;
        self.local_to_world_inverse = invert_affine_or_identity(new_local_to_world);
        self.release_uniform_buffers(false);
    }

    /// Compute view relevance matching `FNiagaraSceneProxy::GetViewRelevance`.
    pub fn get_view_relevance(
        &self,
        view: &FNiagaraSceneViewContext,
    ) -> FNiagaraPrimitiveViewRelevance {
        let Some(rd) = &self.render_data else {
            return FNiagaraPrimitiveViewRelevance::default();
        };
        if !rd.is_rendering_enabled_rt() || !view.supports_niagara_rendering {
            return FNiagaraPrimitiveViewRelevance::default();
        }

        let mut rel = rd.get_view_relevance();
        rel.dynamic_relevance = true;
        rel.draw_relevance = self.is_shown && view.show_particles && view.show_niagara_enabled;
        rel.render_custom_depth = self.render_custom_depth;
        rel.shadow_relevance = self.casts_shadow;
        rel.render_in_main_pass = self.render_in_main_pass;
        rel.uses_lighting_channels =
            self.lighting_channel_mask != self.default_lighting_channel_mask;
        rel.translucent_self_shadow = self.casts_volumetric_translucent_shadow;
        rel.velocity_relevance = self.draws_velocity && rel.opaque && rel.render_in_main_pass;
        rel
    }

    /// Determine whether occlusion queries apply matching `FNiagaraSceneProxy::CanBeOccluded`.
    pub fn can_be_occluded(&self) -> bool {
        match self.occlusion_query_mode {
            ENiagaraOcclusionQueryMode::AlwaysEnabled => true,
            ENiagaraOcclusionQueryMode::AlwaysDisabled => false,
            ENiagaraOcclusionQueryMode::Default => !self.render_custom_depth,
        }
    }

    /// Release all cached custom uniform buffers matching `ReleaseUniformBuffers`.
    pub fn release_uniform_buffers(&mut self, empty_capacity: bool) {
        let expected_count = self
            .render_data
            .as_ref()
            .map_or(0, FNiagaraSystemRenderData::get_num_renderers);
        let retain_cap = if empty_capacity {
            0
        } else {
            expected_count.min(self.custom_uniform_buffers.len())
        };
        self.custom_uniform_buffers.clear();
        if empty_capacity {
            self.custom_uniform_buffers.shrink_to_fit();
        } else {
            self.custom_uniform_buffers.reserve(retain_cap);
        }
    }

    /// Lookup or build a cached custom uniform buffer matching `GetCustomUniformBufferResource`.
    pub fn get_custom_uniform_buffer_resource(
        &mut self,
        has_velocity: bool,
        instance_bounds: FNiagaraBoundsBox,
        previous_local_to_world: [f32; 16],
        scene_output_velocity: bool,
    ) -> &FNiagaraCustomUniformBuffer {
        let mut key_hash =
            hash_combine(u32::from(has_velocity), u32::from(instance_bounds.is_valid));
        for word in &previous_local_to_world {
            key_hash = hash_combine(key_hash, word.to_bits());
        }
        if instance_bounds.is_valid {
            for v in instance_bounds.min.iter().chain(instance_bounds.max.iter()) {
                key_hash = hash_combine(key_hash, v.to_bits());
            }
        }
        if !self.custom_primitive_data.is_empty() {
            let mut crc = 0u32;
            for v in &self.custom_primitive_data {
                crc = hash_combine(crc, v.to_bits());
            }
            key_hash = hash_combine(key_hash, crc);
        }

        let output_velocity = scene_output_velocity || self.always_has_velocity;
        let ltw = self.local_to_world;
        let cpd = self.custom_primitive_data.clone();
        self.custom_uniform_buffers
            .entry(key_hash)
            .or_insert_with(|| FNiagaraCustomUniformBuffer {
                key_hash,
                local_to_world: ltw,
                previous_local_to_world,
                output_velocity,
                instance_bounds: instance_bounds.is_valid.then_some(instance_bounds),
                custom_primitive_data: cpd,
                released: false,
            })
    }

    /// Return `None` when the default primitive UB suffices matching `GetCustomUniformBuffer`.
    pub fn needs_custom_uniform_buffer(
        has_velocity: bool,
        instance_bounds: FNiagaraBoundsBox,
    ) -> bool {
        !(has_velocity && !instance_bounds.is_valid)
    }

    /// Collect dynamic mesh elements and optional debug bounds matching `GetDynamicMeshElements`.
    pub fn get_dynamic_mesh_elements(
        &mut self,
        num_views: usize,
        visibility_map: u32,
        view: &FNiagaraSceneViewContext,
    ) -> FNiagaraGdmeResult {
        let mut result = FNiagaraGdmeResult::default();
        if view.has_fx_system
            && let Some(rd) = &mut self.render_data
        {
            result.drawn_renderers = rd.get_dynamic_mesh_elements(view.allow_gpu_particles);
        }
        if view.show_bounds && view.show_particles && view.show_niagara_enabled {
            for view_idx in 0..num_views.min(32) {
                if (visibility_map & (1u32 << view_idx)) != 0 {
                    result.rendered_bounds_views.push(view_idx);
                    if self.has_custom_occlusion_bounds {
                        result.rendered_custom_occlusion_bounds_views.push(view_idx);
                    }
                }
            }
        }
        result
    }

    /// Collect dynamic ray-tracing instances matching `GetDynamicRayTracingInstances`.
    pub fn get_dynamic_ray_tracing_instances(&mut self) -> usize {
        self.render_data.as_mut().map_or(
            0,
            FNiagaraSystemRenderData::get_dynamic_ray_tracing_instances,
        )
    }

    /// Gather simple lights matching `GatherSimpleLights`.
    pub fn gather_simple_lights(&self, out_lights: &mut Vec<FNiagaraSimpleLight>) {
        if let Some(rd) = &self.render_data {
            rd.gather_simple_lights(out_lights);
        }
    }

    /// Append cached streamable render asset entries matching `GetStreamableRenderAssetInfo`.
    pub fn get_streamable_render_asset_info(
        &self,
        out_assets: &mut Vec<FNiagaraStreamableRenderAssetInfo>,
    ) {
        out_assets.extend_from_slice(&self.streamable_render_assets);
    }

    /// Return proxy dynamic data matching `GetProxyDynamicData`.
    pub fn get_proxy_dynamic_data(&self) -> FNiagaraProxyDynamicData {
        self.dynamic_data
    }

    /// Set proxy dynamic data matching `SetProxyDynamicData`.
    pub fn set_proxy_dynamic_data(&mut self, data: FNiagaraProxyDynamicData) {
        self.dynamic_data = data;
    }

    /// Compute estimated allocated size matching `GetAllocatedSize`.
    pub fn get_allocated_size(&self, is_game_thread: bool) -> u32 {
        let mut size = self
            .render_data
            .as_ref()
            .map_or(0, |rd| rd.get_dynamic_data_size(is_game_thread));
        size += (self.streamable_render_assets.len()
            * std::mem::size_of::<FNiagaraStreamableRenderAssetInfo>()) as u32;
        size
    }
}

/// Combine two 32-bit hashes using UE `HashCombine` formula.
fn hash_combine(a: u32, b: u32) -> u32 {
    a ^ (b
        .wrapping_add(0x9e37_79b9)
        .wrapping_add(a << 6)
        .wrapping_add(a >> 2))
}

/// Construct a 4x4 row-major identity matrix.
fn identity_matrix() -> [f32; 16] {
    [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]
}

/// Invert a row-major rigid/scale+translation matrix, falling back to identity if singular.
fn invert_affine_or_identity(m: [f32; 16]) -> [f32; 16] {
    let sx = m[0] * m[0] + m[1] * m[1] + m[2] * m[2];
    let sy = m[4] * m[4] + m[5] * m[5] + m[6] * m[6];
    let sz = m[8] * m[8] + m[9] * m[9] + m[10] * m[10];
    if sx < 1.0e-12 || sy < 1.0e-12 || sz < 1.0e-12 {
        return identity_matrix();
    }
    let inv_x = [m[0] / sx, m[4] / sy, m[8] / sz];
    let inv_y = [m[1] / sx, m[5] / sy, m[9] / sz];
    let inv_z = [m[2] / sx, m[6] / sy, m[10] / sz];
    let tx = m[12];
    let ty = m[13];
    let tz = m[14];
    let inv_tx = -(tx * inv_x[0] + ty * inv_y[0] + tz * inv_z[0]);
    let inv_ty = -(tx * inv_x[1] + ty * inv_y[1] + tz * inv_z[1]);
    let inv_tz = -(tx * inv_x[2] + ty * inv_y[2] + tz * inv_z[2]);
    [
        inv_x[0], inv_x[1], inv_x[2], 0.0, inv_y[0], inv_y[1], inv_y[2], 0.0, inv_z[0], inv_z[1],
        inv_z[2], 0.0, inv_tx, inv_ty, inv_tz, 1.0,
    ]
}
