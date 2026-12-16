use crate::compiled_data::ENiagaraSimTarget;
use crate::niagara_volume_renderer_properties::UNiagaraVolumeRendererProperties;
use crate::renderer_properties::ENiagaraRendererSourceDataMode;
use std::sync::atomic::{AtomicBool, Ordering};

static VOLUME_RENDERER_ENABLED: AtomicBool = AtomicBool::new(true);

/// One heterogeneous volume render element emitted for a particle or emitter matching `FHeterogeneousVolumeData`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FHeterogeneousVolumeInstanceData {
    pub voxel_resolution: [i32; 3],
    pub step_factor: f32,
    pub shadow_step_factor: f32,
    pub shadow_bias_factor: f32,
    pub lighting_downsample_factor: f32,
    pub sort_priority: i32,
    pub instance_position: [f32; 3],
    pub instance_rotation: [f32; 4],
    pub instance_scale: [f32; 3],
    pub half_extent: [f32; 3],
}

/// Per-frame dynamic data packet matching `NiagaraRendererVolumesLocal::FVolumeDynamicData`.
#[derive(Clone, Debug, PartialEq)]
pub struct FVolumeDynamicData {
    pub material_path: String,
    pub default_position: [f32; 3],
    pub default_rotation: [f32; 4],
    pub default_scale: [f32; 3],
    pub default_renderer_visibility_tag: i32,
    pub default_volume_resolution_max_axis: i32,
    pub default_volume_world_space_size: [f32; 3],
    pub volume_resolution_max_axis: i32,
    pub volume_world_space_size: [f32; 3],
    pub step_factor: f32,
    pub shadow_step_factor: f32,
    pub shadow_bias_factor: f32,
    pub lighting_downsample_factor: f32,
}

impl FVolumeDynamicData {
    /// Override slot-0 material matching `FVolumeDynamicData::ApplyMaterialOverride`.
    pub fn apply_material_override(&mut self, material_index: i32, material_override: &str) {
        if material_index == 0 && !material_override.is_empty() {
            self.material_path = material_override.to_string();
        }
    }
}

/// Per-particle input sample read by `FNiagaraRendererVolumes::collect_volume_instances`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FVolumeParticleSample {
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
    pub visibility_tag: i32,
    pub resolution_max_axis: i32,
    pub world_space_size: [f32; 3],
}

/// Compute aspect-preserving voxel grid resolution clamped to `>= 1` per axis matching `CalculateVoxelResolution`.
pub fn calculate_voxel_resolution(
    world_space_size: [f32; 3],
    resolution_max_axis: i32,
) -> [i32; 3] {
    let abs_size = [
        world_space_size[0].abs(),
        world_space_size[1].abs(),
        world_space_size[2].abs(),
    ];
    let max_dim = abs_size[0].max(abs_size[1]).max(abs_size[2]);
    let factor = if max_dim > 0.0 {
        let inv = 1.0 / max_dim;
        [abs_size[0] * inv, abs_size[1] * inv, abs_size[2] * inv]
    } else {
        [0.0; 3]
    };
    let max_res = resolution_max_axis as f32;
    [
        ((factor[0] * max_res).ceil() as i32).max(1),
        ((factor[1] * max_res).ceil() as i32).max(1),
        ((factor[2] * max_res).ceil() as i32).max(1),
    ]
}

/// Heterogeneous volume renderer matching UE `FNiagaraRendererVolumes`.
#[derive(Clone, Debug)]
pub struct FNiagaraRendererVolumes {
    pub source_mode: ENiagaraRendererSourceDataMode,
    pub renderer_visibility_tag: i32,
    pub sim_target: ENiagaraSimTarget,
    pub platform_supports_heterogeneous_volumes: bool,
}

impl FNiagaraRendererVolumes {
    /// Configure `fx.Niagara.VolumeRenderer.Enabled` CVar.
    pub fn set_renderer_enabled_cvar(enabled: bool) {
        VOLUME_RENDERER_ENABLED.store(enabled, Ordering::Release);
    }

    /// Construct a volume renderer bound to `properties` matching `FNiagaraRendererVolumes::FNiagaraRendererVolumes`.
    pub fn new(
        properties: &UNiagaraVolumeRendererProperties,
        sim_target: ENiagaraSimTarget,
        platform_supports_heterogeneous_volumes: bool,
    ) -> Self {
        Self {
            source_mode: properties.source_mode,
            renderer_visibility_tag: properties.renderer_visibility,
            sim_target,
            platform_supports_heterogeneous_volumes,
        }
    }

    /// Generate per-frame `FVolumeDynamicData` matching `FNiagaraRendererVolumes::GenerateDynamicData`.
    #[allow(clippy::too_many_arguments)]
    pub fn generate_dynamic_data(
        &self,
        properties: &UNiagaraVolumeRendererProperties,
        material_path: Option<&str>,
        num_particles: usize,
        emitter_vis_tag_override: Option<i32>,
        emitter_resolution_max_axis: Option<i32>,
        emitter_world_space_size: Option<[f32; 3]>,
    ) -> Option<FVolumeDynamicData> {
        if !VOLUME_RENDERER_ENABLED.load(Ordering::Acquire)
            || !self.platform_supports_heterogeneous_volumes
            || !properties.b_is_enabled
        {
            return None;
        }
        if self.source_mode != ENiagaraRendererSourceDataMode::Emitter
            && (num_particles == 0 || self.sim_target != ENiagaraSimTarget::CPUSim)
        {
            return None;
        }
        let mat = material_path.or(properties.material_path.as_deref())?;
        let vis_tag = emitter_vis_tag_override.unwrap_or(properties.renderer_visibility);
        if self.source_mode == ENiagaraRendererSourceDataMode::Emitter
            && vis_tag != self.renderer_visibility_tag
        {
            return None;
        }
        let res_max_axis = emitter_resolution_max_axis
            .unwrap_or(UNiagaraVolumeRendererProperties::DEFAULT_VOLUME_RESOLUTION_MAX_AXIS);
        let world_size = emitter_world_space_size
            .unwrap_or(UNiagaraVolumeRendererProperties::DEFAULT_VOLUME_WORLD_SPACE_SIZE);
        Some(FVolumeDynamicData {
            material_path: mat.to_string(),
            default_position: [0.0; 3],
            default_rotation: UNiagaraVolumeRendererProperties::DEFAULT_VOLUME_ROTATION,
            default_scale: UNiagaraVolumeRendererProperties::DEFAULT_VOLUME_SCALE,
            default_renderer_visibility_tag: vis_tag,
            default_volume_resolution_max_axis: res_max_axis,
            default_volume_world_space_size: world_size,
            volume_resolution_max_axis: res_max_axis,
            volume_world_space_size: world_size,
            step_factor: properties.step_factor,
            shadow_step_factor: properties.shadow_step_factor,
            shadow_bias_factor: properties.shadow_bias_factor,
            lighting_downsample_factor: properties.lighting_downsample_factor,
        })
    }

    /// Build heterogeneous volume mesh elements for either emitter or particle mode matching `GetDynamicMeshElements`.
    pub fn collect_volume_instances(
        &self,
        dynamic_data: &FVolumeDynamicData,
        particles: &[FVolumeParticleSample],
        sort_priority: i32,
    ) -> Vec<FHeterogeneousVolumeInstanceData> {
        let mut out = Vec::new();
        if self.source_mode == ENiagaraRendererSourceDataMode::Particles {
            for p in particles {
                let abs_size = [
                    p.world_space_size[0].abs(),
                    p.world_space_size[1].abs(),
                    p.world_space_size[2].abs(),
                ];
                let min_scale = p.scale[0].abs().min(p.scale[1].abs()).min(p.scale[2].abs());
                let size_sq = abs_size[0] * abs_size[0]
                    + abs_size[1] * abs_size[1]
                    + abs_size[2] * abs_size[2];
                if p.visibility_tag != self.renderer_visibility_tag
                    || min_scale < 1.0e-8
                    || size_sq < 1.0e-8
                {
                    continue;
                }
                let q_len = (p.rotation[0] * p.rotation[0]
                    + p.rotation[1] * p.rotation[1]
                    + p.rotation[2] * p.rotation[2]
                    + p.rotation[3] * p.rotation[3])
                    .sqrt();
                let rot = if q_len > 1.0e-6 {
                    [
                        p.rotation[0] / q_len,
                        p.rotation[1] / q_len,
                        p.rotation[2] / q_len,
                        p.rotation[3] / q_len,
                    ]
                } else {
                    [0.0, 0.0, 0.0, 1.0]
                };
                out.push(FHeterogeneousVolumeInstanceData {
                    voxel_resolution: calculate_voxel_resolution(abs_size, p.resolution_max_axis),
                    step_factor: dynamic_data.step_factor,
                    shadow_step_factor: dynamic_data.shadow_step_factor,
                    shadow_bias_factor: dynamic_data.shadow_bias_factor,
                    lighting_downsample_factor: dynamic_data.lighting_downsample_factor,
                    sort_priority,
                    instance_position: p.position,
                    instance_rotation: rot,
                    instance_scale: p.scale,
                    half_extent: [abs_size[0] * 0.5, abs_size[1] * 0.5, abs_size[2] * 0.5],
                });
            }
        } else {
            let sz = dynamic_data.volume_world_space_size;
            out.push(FHeterogeneousVolumeInstanceData {
                voxel_resolution: calculate_voxel_resolution(
                    sz,
                    dynamic_data.volume_resolution_max_axis,
                ),
                step_factor: dynamic_data.step_factor,
                shadow_step_factor: dynamic_data.shadow_step_factor,
                shadow_bias_factor: dynamic_data.shadow_bias_factor,
                lighting_downsample_factor: dynamic_data.lighting_downsample_factor,
                sort_priority,
                instance_position: dynamic_data.default_position,
                instance_rotation: dynamic_data.default_rotation,
                instance_scale: dynamic_data.default_scale,
                half_extent: [sz[0].abs() * 0.5, sz[1].abs() * 0.5, sz[2].abs() * 0.5],
            });
        }
        out
    }
}
