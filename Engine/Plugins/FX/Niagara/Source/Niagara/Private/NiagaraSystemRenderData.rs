use crate::renderer_properties::ENiagaraRendererMotionVectorSetting;
use smallvec::SmallVec;

/// Feature level identifier matching UE `ERHIFeatureLevel::Type`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraFeatureLevel {
    ES31,
    SM5,
    #[default]
    SM6,
}

/// View relevance flags matching the subset of UE `FPrimitiveViewRelevance` used by Niagara.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraPrimitiveViewRelevance {
    pub draw_relevance: bool,
    pub shadow_relevance: bool,
    pub dynamic_relevance: bool,
    pub opaque: bool,
    pub normal_translucency: bool,
    pub separate_translucency: bool,
    pub render_custom_depth: bool,
    pub render_in_main_pass: bool,
    pub uses_lighting_channels: bool,
    pub translucent_self_shadow: bool,
    pub velocity_relevance: bool,
    pub distortion_relevance: bool,
}

impl FNiagaraPrimitiveViewRelevance {
    /// Bitwise OR combine another view relevance matching `FPrimitiveViewRelevance::operator|=`.
    pub fn combine_assign(&mut self, other: Self) {
        self.draw_relevance |= other.draw_relevance;
        self.shadow_relevance |= other.shadow_relevance;
        self.dynamic_relevance |= other.dynamic_relevance;
        self.opaque |= other.opaque;
        self.normal_translucency |= other.normal_translucency;
        self.separate_translucency |= other.separate_translucency;
        self.render_custom_depth |= other.render_custom_depth;
        self.render_in_main_pass |= other.render_in_main_pass;
        self.uses_lighting_channels |= other.uses_lighting_channels;
        self.translucent_self_shadow |= other.translucent_self_shadow;
        self.velocity_relevance |= other.velocity_relevance;
        self.distortion_relevance |= other.distortion_relevance;
    }
}

/// Material override descriptor matching `FNiagaraSystemRenderData::FMaterialOverride`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FMaterialOverride {
    pub material_id: u64,
    pub emitter_renderer_property_id: u64,
    pub material_sub_index: u32,
}

/// Execution index mapping a system renderer back to its owning emitter matching `FNiagaraRendererExecutionIndex`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraRendererExecutionIndex {
    pub emitter_index: usize,
    pub emitter_renderer_index: usize,
    pub system_renderer_index: usize,
}

/// Simple particle light payload gathered by `GatherSimpleLights`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNiagaraSimpleLight {
    pub position: [f32; 3],
    pub radius: f32,
    pub color: [f32; 3],
    pub exponent: f32,
}

/// Dynamic render data packet produced per renderer per frame matching `FNiagaraDynamicDataBase`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraDynamicDataPacket {
    pub allocated_bytes: u32,
    pub emitter_property_id: u64,
    pub material_overrides: Vec<(u32, u64)>,
}

impl FNiagaraDynamicDataPacket {
    /// Apply a material override at `sub_index` matching `FNiagaraDynamicDataBase::ApplyMaterialOverride`.
    pub fn apply_material_override(&mut self, sub_index: u32, material_id: u64) {
        if let Some((_, existing)) = self
            .material_overrides
            .iter_mut()
            .find(|(idx, _)| *idx == sub_index)
        {
            *existing = material_id;
        } else {
            self.material_overrides.push((sub_index, material_id));
        }
    }
}

/// Renderer snapshot and runtime state managed by `FNiagaraSystemRenderData`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNiagaraManagedRenderer {
    pub renderer_property_id: u64,
    pub is_gpu_compute_sim: bool,
    pub is_active: bool,
    pub motion_vector_setting: ENiagaraRendererMotionVectorSetting,
    pub use_heterogeneous_volumes: bool,
    pub has_lights: bool,
    pub view_relevance: FNiagaraPrimitiveViewRelevance,
    pub dynamic_data_bytes: u32,
    pub dynamic_data: Option<FNiagaraDynamicDataPacket>,
    pub rt_resources_created: bool,
    pub rt_resources_released: bool,
    pub concurrent_destroyed: bool,
    pub gdme_invocations: u32,
    pub ray_tracing_invocations: u32,
    pub post_tick_invocations: u32,
    pub system_complete_invocations: u32,
    pub lights: Vec<FNiagaraSimpleLight>,
}

/// Deferred command pushing dynamic data to a renderer matching `FSetDynamicDataCommand`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FSetDynamicDataCommand {
    pub renderer_index: usize,
    pub dynamic_data: Option<FNiagaraDynamicDataPacket>,
}

/// Inline command list matching `TArray<FSetDynamicDataCommand, TInlineAllocator<8>>`.
pub type FSetDynamicDataCommandList = SmallVec<[FSetDynamicDataCommand; 8]>;

/// Emitter descriptor used when recaching or generating dynamic data commands.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNiagaraRenderEmitterSnapshot {
    pub is_enabled: bool,
    pub is_disabled: bool,
    pub is_disabled_from_isolation: bool,
    pub is_complete: bool,
    pub particle_data_initialized: bool,
    pub enabled_renderers: Vec<FNiagaraManagedRenderer>,
}

/// System snapshot passed to `FNiagaraSystemRenderData` lifecycle methods.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNiagaraRenderSystemSnapshot {
    pub is_complete: bool,
    pub renderer_draw_order: Vec<usize>,
    pub renderer_post_tick_order: Vec<FNiagaraRendererExecutionIndex>,
    pub renderer_completion_order: Vec<FNiagaraRendererExecutionIndex>,
    pub emitters: Vec<FNiagaraRenderEmitterSnapshot>,
}

/// All render-thread and game-thread renderer data for one Niagara system matching UE `FNiagaraSystemRenderData`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraSystemRenderData {
    pub emitter_renderers_gt: Vec<Option<FNiagaraManagedRenderer>>,
    pub emitter_renderers_rt: Vec<Option<FNiagaraManagedRenderer>>,
    pub renderer_draw_order: Vec<usize>,
    pub rendering_enabled_gt: bool,
    pub rendering_enabled_rt: bool,
    pub any_motion_blur_enabled: bool,
    pub any_heterogeneous_volumes_enabled: bool,
    pub feature_level: ENiagaraFeatureLevel,
}

impl FNiagaraSystemRenderData {
    /// Create render data for a system snapshot matching `FNiagaraSystemRenderData` constructor.
    pub fn new(system: &FNiagaraRenderSystemSnapshot, feature_level: ENiagaraFeatureLevel) -> Self {
        let mut data = Self {
            emitter_renderers_gt: Vec::new(),
            emitter_renderers_rt: Vec::new(),
            renderer_draw_order: system.renderer_draw_order.clone(),
            rendering_enabled_gt: true,
            rendering_enabled_rt: true,
            any_motion_blur_enabled: false,
            any_heterogeneous_volumes_enabled: false,
            feature_level,
        };
        data.recache_renderers(system);
        data
    }

    /// Execute queued dynamic data commands on render-thread renderers matching `ExecuteDynamicDataCommands_RenderThread`.
    pub fn execute_dynamic_data_commands_render_thread(
        &mut self,
        commands: &[FSetDynamicDataCommand],
    ) {
        for cmd in commands {
            if let Some(Some(renderer)) = self.emitter_renderers_rt.get_mut(cmd.renderer_index) {
                renderer.dynamic_data_bytes = cmd
                    .dynamic_data
                    .as_ref()
                    .map_or(0, |packet| packet.allocated_bytes);
                renderer.dynamic_data = cmd.dynamic_data.clone();
            }
        }
    }

    /// Create render-thread resources on all active renderers matching `CreateRenderThreadResources`.
    pub fn create_render_thread_resources(&mut self) {
        for renderer in self.emitter_renderers_rt.iter_mut().flatten() {
            renderer.rt_resources_created = true;
            renderer.rt_resources_released = false;
        }
    }

    /// Release render-thread resources on all renderers matching `ReleaseRenderThreadResources`.
    pub fn release_render_thread_resources(&mut self) {
        for renderer in self.emitter_renderers_rt.iter_mut().flatten() {
            renderer.rt_resources_released = true;
            renderer.rt_resources_created = false;
        }
    }

    /// Free concurrent game-thread render state and clear GT list matching `DestroyRenderState_Concurrent`.
    pub fn destroy_render_state_concurrent(&mut self) {
        for renderer in self.emitter_renderers_gt.iter_mut().flatten() {
            renderer.concurrent_destroyed = true;
        }
        self.emitter_renderers_gt.clear();
    }

    /// Release and clear render-thread renderers matching `Destroy_RenderThread`.
    pub fn destroy_render_thread(&mut self) {
        for renderer in self.emitter_renderers_rt.iter_mut().flatten() {
            renderer.rt_resources_released = true;
            renderer.rt_resources_created = false;
        }
        self.emitter_renderers_rt.clear();
    }

    /// Compute combined view relevance from all RT renderers matching `GetViewRelevance`.
    pub fn get_view_relevance(&self) -> FNiagaraPrimitiveViewRelevance {
        let mut relevance = FNiagaraPrimitiveViewRelevance::default();
        if self.is_rendering_enabled_rt() {
            for renderer in self.emitter_renderers_rt.iter().flatten() {
                relevance.combine_assign(renderer.view_relevance);
            }
        }
        relevance
    }

    /// Sum dynamic data bytes for GT or RT renderers matching `GetDynamicDataSize`.
    pub fn get_dynamic_data_size(&self, is_game_thread: bool) -> u32 {
        let list = if is_game_thread {
            &self.emitter_renderers_gt
        } else {
            &self.emitter_renderers_rt
        };
        list.iter()
            .flatten()
            .map(|renderer| renderer.dynamic_data_bytes)
            .sum()
    }

    /// Generate deferred dynamic data commands for all renderers matching `GenerateSetDynamicDataCommands`.
    pub fn generate_set_dynamic_data_commands(
        &self,
        commands: &mut FSetDynamicDataCommandList,
        system: Option<&FNiagaraRenderSystemSnapshot>,
        material_overrides: &[FMaterialOverride],
    ) {
        let Some(system_inst) = system else {
            for (idx, renderer) in self.emitter_renderers_gt.iter().enumerate() {
                if renderer.is_some() {
                    commands.push(FSetDynamicDataCommand {
                        renderer_index: idx,
                        dynamic_data: None,
                    });
                }
            }
            return;
        };

        let num_emitter_renderers = self.emitter_renderers_gt.len();
        if num_emitter_renderers == 0 {
            return;
        }
        commands.reserve(num_emitter_renderers);

        let mut renderer_index = 0usize;
        for emitter in &system_inst.emitters {
            if !emitter.is_enabled {
                continue;
            }
            for props in &emitter.enabled_renderers {
                if renderer_index >= num_emitter_renderers {
                    renderer_index += 1;
                    continue;
                }
                if let Some(Some(renderer)) = self.emitter_renderers_gt.get(renderer_index)
                    && props.is_active
                {
                    let editor_enabled = !emitter.is_disabled_from_isolation;
                    let mut new_data = None;
                    if editor_enabled && !emitter.is_complete && !system_inst.is_complete {
                        let mut packet = FNiagaraDynamicDataPacket {
                            allocated_bytes: renderer.dynamic_data_bytes.max(64),
                            emitter_property_id: props.renderer_property_id,
                            material_overrides: Vec::new(),
                        };
                        for mat_override in material_overrides {
                            if mat_override.emitter_renderer_property_id
                                == props.renderer_property_id
                            {
                                packet.apply_material_override(
                                    mat_override.material_sub_index,
                                    mat_override.material_id,
                                );
                            }
                        }
                        new_data = Some(packet);
                    }
                    commands.push(FSetDynamicDataCommand {
                        renderer_index,
                        dynamic_data: new_data,
                    });
                }
                renderer_index += 1;
            }
        }

        if renderer_index > num_emitter_renderers && commands.len() > num_emitter_renderers {
            commands.truncate(num_emitter_renderers);
        }
    }

    /// Invoke GDME in draw order, skipping GPU renderers when disallowed matching `GetDynamicMeshElements`.
    pub fn get_dynamic_mesh_elements(&mut self, allow_gpu_particles: bool) -> Vec<usize> {
        let mut drawn = Vec::new();
        for &renderer_idx in &self.renderer_draw_order {
            if let Some(Some(renderer)) = self.emitter_renderers_rt.get_mut(renderer_idx)
                && (!renderer.is_gpu_compute_sim || allow_gpu_particles)
            {
                renderer.gdme_invocations += 1;
                drawn.push(renderer_idx);
            }
        }
        drawn
    }

    /// Collect dynamic ray-tracing instances across RT renderers matching `GetDynamicRayTracingInstances`.
    pub fn get_dynamic_ray_tracing_instances(&mut self) -> usize {
        let mut count = 0usize;
        for renderer in self.emitter_renderers_rt.iter_mut().flatten() {
            renderer.ray_tracing_invocations += 1;
            count += 1;
        }
        count
    }

    /// Gather simple lights from RT renderers that emit lights matching `GatherSimpleLights`.
    pub fn gather_simple_lights(&self, out_lights: &mut Vec<FNiagaraSimpleLight>) {
        for renderer in self.emitter_renderers_rt.iter().flatten() {
            if renderer.has_lights {
                out_lights.extend_from_slice(&renderer.lights);
            }
        }
    }

    /// Rebuild GT and RT renderers from a system snapshot matching `RecacheRenderers`.
    pub fn recache_renderers(&mut self, system: &FNiagaraRenderSystemSnapshot) {
        self.destroy_render_state_concurrent();
        self.renderer_draw_order = system.renderer_draw_order.clone();
        self.emitter_renderers_gt
            .reserve(self.renderer_draw_order.len());
        self.any_motion_blur_enabled = false;
        self.any_heterogeneous_volumes_enabled = false;

        for emitter in &system.emitters {
            if !emitter.is_enabled {
                continue;
            }
            for props in &emitter.enabled_renderers {
                let mut new_renderer = None;
                if props.is_active && emitter.particle_data_initialized && !emitter.is_disabled {
                    if props.motion_vector_setting != ENiagaraRendererMotionVectorSetting::Disable {
                        self.any_motion_blur_enabled = true;
                    }
                    if props.use_heterogeneous_volumes {
                        self.any_heterogeneous_volumes_enabled = true;
                    }
                    new_renderer = Some(props.clone());
                }
                self.emitter_renderers_gt.push(new_renderer);
            }
        }

        if !self.emitter_renderers_gt.is_empty()
            && self.emitter_renderers_gt.len() != self.renderer_draw_order.len()
        {
            self.emitter_renderers_gt.clear();
        }

        let copy_for_rt = self.emitter_renderers_gt.clone();
        self.destroy_render_thread();
        self.emitter_renderers_rt = copy_for_rt;
    }

    /// Run post-tick callbacks in system post-tick order matching `PostTickRenderers`.
    pub fn post_tick_renderers(&mut self, system: &FNiagaraRenderSystemSnapshot) -> Vec<usize> {
        let mut invoked = Vec::new();
        if self.emitter_renderers_gt.is_empty() {
            return invoked;
        }
        for exec_idx in &system.renderer_post_tick_order {
            if let Some(emitter) = system.emitters.get(exec_idx.emitter_index)
                && !emitter.is_complete
                && exec_idx.emitter_renderer_index < emitter.enabled_renderers.len()
                && let Some(Some(renderer)) = self
                    .emitter_renderers_gt
                    .get_mut(exec_idx.system_renderer_index)
            {
                renderer.post_tick_invocations += 1;
                invoked.push(exec_idx.system_renderer_index);
            }
        }
        invoked
    }

    /// Run system-completion callbacks in completion order matching `OnSystemComplete`.
    pub fn on_system_complete(&mut self, system: &FNiagaraRenderSystemSnapshot) -> Vec<usize> {
        let mut invoked = Vec::new();
        if self.emitter_renderers_gt.is_empty() || system.emitters.is_empty() {
            return invoked;
        }
        for exec_idx in &system.renderer_completion_order {
            if let Some(emitter) = system.emitters.get(exec_idx.emitter_index)
                && exec_idx.emitter_renderer_index < emitter.enabled_renderers.len()
                && let Some(Some(renderer)) = self
                    .emitter_renderers_gt
                    .get_mut(exec_idx.system_renderer_index)
            {
                renderer.system_complete_invocations += 1;
                invoked.push(exec_idx.system_renderer_index);
            }
        }
        invoked
    }

    /// Toggle game-thread and render-thread rendering enabled flags matching `SetRenderingEnabled_GT`.
    pub fn set_rendering_enabled_gt(&mut self, enabled: bool) {
        if self.rendering_enabled_gt != enabled {
            self.rendering_enabled_gt = enabled;
            self.rendering_enabled_rt = enabled;
        }
    }

    /// Check whether GT rendering is active matching `IsRenderingEnabled_GT`.
    pub fn is_rendering_enabled_gt(&self) -> bool {
        self.rendering_enabled_gt && !self.emitter_renderers_gt.is_empty()
    }

    /// Check whether RT rendering is active matching `IsRenderingEnabled_RT`.
    pub fn is_rendering_enabled_rt(&self) -> bool {
        self.rendering_enabled_rt && !self.emitter_renderers_rt.is_empty()
    }

    /// Check if any renderer requests motion vectors matching `HasAnyMotionBlurEnabled`.
    pub fn has_any_motion_blur_enabled(&self) -> bool {
        self.any_motion_blur_enabled
    }

    /// Check if any renderer uses heterogeneous volumes matching `HasAnyHeterogeneousVolumesEnabled`.
    pub fn has_any_heterogeneous_volumes_enabled(&self) -> bool {
        self.any_heterogeneous_volumes_enabled
    }

    /// Return the configured renderer draw order count matching `GetNumRenderers`.
    pub fn get_num_renderers(&self) -> usize {
        self.renderer_draw_order.len()
    }
}
