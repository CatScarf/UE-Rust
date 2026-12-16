use crate::compiled_data::ENiagaraSimTarget;
use crate::niagara_renderer_material_parameters::FNiagaraRendererMaterialParameters;
use crate::renderer_properties::ENiagaraRendererSourceDataMode;

/// Vertex-factory attribute slot indices matching `ENiagaraVolumeVFLayout::Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(usize)]
pub enum ENiagaraVolumeVFLayout {
    Position = 0,
    Rotation = 1,
    Scale = 2,
    RendererVisibilityTag = 3,
    VolumeResolutionMaxAxis = 4,
    VolumeWorldSpaceSize = 5,
}

impl ENiagaraVolumeVFLayout {
    /// Number of bound volume vertex-factory attributes.
    pub const NUM: usize = 6;
}

/// Axis-aligned bounding box returned by `FNiagaraBoundsCalculatorVolumes`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FVolumeBoundsBox {
    pub min: [f32; 3],
    pub max: [f32; 3],
    pub valid: bool,
}

/// Volume renderer properties matching UE `UNiagaraVolumeRendererProperties`.
#[derive(Clone, Debug, PartialEq)]
pub struct UNiagaraVolumeRendererProperties {
    pub material_path: Option<String>,
    pub mic_material_path: Option<String>,
    pub material_parameter_binding: String,
    pub source_mode: ENiagaraRendererSourceDataMode,
    pub renderer_visibility: i32,
    pub step_factor: f32,
    pub lighting_downsample_factor: f32,
    pub shadow_step_factor: f32,
    pub shadow_bias_factor: f32,
    pub position_binding: String,
    pub rotation_binding: String,
    pub scale_binding: String,
    pub renderer_visibility_tag_binding: String,
    pub volume_resolution_max_axis_binding: String,
    pub volume_world_space_size_binding: String,
    pub material_parameters: FNiagaraRendererMaterialParameters,
    pub b_is_enabled: bool,
}

impl Default for UNiagaraVolumeRendererProperties {
    /// Construct with exact UE 6 default attribute bindings and raymarch step factors.
    fn default() -> Self {
        Self {
            material_path: None,
            mic_material_path: None,
            material_parameter_binding: String::new(),
            source_mode: ENiagaraRendererSourceDataMode::Emitter,
            renderer_visibility: 0,
            step_factor: Self::DEFAULT_STEP_FACTOR,
            lighting_downsample_factor: Self::DEFAULT_LIGHTING_DOWNSAMPLE_FACTOR,
            shadow_step_factor: Self::DEFAULT_SHADOW_STEP_FACTOR,
            shadow_bias_factor: Self::DEFAULT_SHADOW_BIAS_FACTOR,
            position_binding: "Particles.Position".to_string(),
            rotation_binding: "Particles.VolumeRotation".to_string(),
            scale_binding: "Particles.VolumeScale".to_string(),
            renderer_visibility_tag_binding: "Particles.RibbonID".to_string(),
            volume_resolution_max_axis_binding: "Particles.VolumeResolutionMaxAxis".to_string(),
            volume_world_space_size_binding: "Particles.VolumeWorldSpaceSize".to_string(),
            material_parameters: FNiagaraRendererMaterialParameters::default(),
            b_is_enabled: true,
        }
    }
}

impl UNiagaraVolumeRendererProperties {
    /// Default volume rotation quaternion (`Identity`).
    pub const DEFAULT_VOLUME_ROTATION: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
    /// Default volume scale (`[1, 1, 1]`).
    pub const DEFAULT_VOLUME_SCALE: [f32; 3] = [1.0, 1.0, 1.0];
    /// Default volume max axis resolution (`0`).
    pub const DEFAULT_VOLUME_RESOLUTION_MAX_AXIS: i32 = 0;
    /// Default volume world space size (`[0, 0, 0]`).
    pub const DEFAULT_VOLUME_WORLD_SPACE_SIZE: [f32; 3] = [0.0, 0.0, 0.0];
    /// Default primary raymarch step factor (`1.0`).
    pub const DEFAULT_STEP_FACTOR: f32 = 1.0;
    /// Default shadow raymarch step factor (`2.0`).
    pub const DEFAULT_SHADOW_STEP_FACTOR: f32 = 2.0;
    /// Default shadow bias factor (`0.5`).
    pub const DEFAULT_SHADOW_BIAS_FACTOR: f32 = 0.5;
    /// Default lighting cache downsample factor (`2.0`).
    pub const DEFAULT_LIGHTING_DOWNSAMPLE_FACTOR: f32 = 2.0;

    /// Return whether `sim_target` is supported matching `IsSimTargetSupported`.
    pub fn is_sim_target_supported(&self, sim_target: ENiagaraSimTarget) -> bool {
        sim_target == ENiagaraSimTarget::CPUSim
            || self.source_mode == ENiagaraRendererSourceDataMode::Emitter
    }

    /// Return true when dynamic material parameters require MIDs matching `NeedsMIDsForMaterials`.
    pub fn needs_mids_for_materials(&self) -> bool {
        self.material_parameters.has_any_bindings()
    }

    /// Return true because volume renderers always use Heterogeneous Volumes matching `UseHeterogeneousVolumes`.
    pub fn use_heterogeneous_volumes(&self) -> bool {
        true
    }

    /// Resolve effective material path (parameter binding override -> MIC -> base material) matching `GetUsedMaterials`.
    pub fn resolve_used_material(&self, bound_material_override: Option<&str>) -> Option<String> {
        bound_material_override
            .map(str::to_string)
            .or_else(|| self.mic_material_path.clone())
            .or_else(|| self.material_path.clone())
    }

    /// Return the 6 attribute binding names in `ENiagaraVolumeVFLayout` order.
    pub fn attribute_binding_names(&self) -> [&str; ENiagaraVolumeVFLayout::NUM] {
        [
            &self.position_binding,
            &self.rotation_binding,
            &self.scale_binding,
            &self.renderer_visibility_tag_binding,
            &self.volume_resolution_max_axis_binding,
            &self.volume_world_space_size_binding,
        ]
    }

    /// Compute particle-mode volume bounds expanded by rotated half-diagonal matching `FNiagaraBoundsCalculatorVolumes::CalculateBounds`.
    pub fn calculate_particle_bounds(
        &self,
        positions: &[[f32; 3]],
        world_space_sizes: Option<&[[f32; 3]]>,
        scales: Option<&[[f32; 3]]>,
    ) -> FVolumeBoundsBox {
        if self.source_mode == ENiagaraRendererSourceDataMode::Emitter || positions.is_empty() {
            return FVolumeBoundsBox::default();
        }
        let mut min = positions[0];
        let mut max = positions[0];
        for p in positions.iter().skip(1) {
            for c in 0..3 {
                min[c] = min[c].min(p[c]);
                max[c] = max[c].max(p[c]);
            }
        }
        let max_size = world_space_sizes
            .filter(|s| !s.is_empty())
            .map(|sizes| {
                let mut m = [0.0f32; 3];
                for s in sizes {
                    for c in 0..3 {
                        m[c] = m[c].max(s[c].abs());
                    }
                }
                m
            })
            .unwrap_or(Self::DEFAULT_VOLUME_WORLD_SPACE_SIZE);
        let max_scale = scales
            .filter(|s| !s.is_empty())
            .map(|sc| {
                let mut m = [0.0f32; 3];
                for s in sc {
                    for c in 0..3 {
                        m[c] = m[c].max(s[c].abs());
                    }
                }
                m
            })
            .unwrap_or(Self::DEFAULT_VOLUME_SCALE);
        let half_diag = [
            max_size[0] * max_scale[0] * 0.5,
            max_size[1] * max_scale[1] * 0.5,
            max_size[2] * max_scale[2] * 0.5,
        ];
        let expand = (half_diag[0] * half_diag[0]
            + half_diag[1] * half_diag[1]
            + half_diag[2] * half_diag[2])
            .sqrt();
        FVolumeBoundsBox {
            min: [min[0] - expand, min[1] - expand, min[2] - expand],
            max: [max[0] + expand, max[1] + expand, max[2] + expand],
            valid: true,
        }
    }
}
