use crate::FParticle;
use crate::compiled_data::ENiagaraSimTarget;
use crate::dataset::FNiagaraDataBuffer;
use crate::niagara_light_renderer_properties::{
    ENiagaraLightRadiusOwnerScaleMode, ENiagaraRendererSourceDataMode,
    UNiagaraLightRendererProperties,
};
use ue_core::transform::{FTransform, FVector};

/// Simple light payload matching Unreal's `FSimpleLightEntry`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FSimpleLightEntry {
    pub color: [f32; 3],
    pub radius: f32,
    pub exponent: f32,
    pub inverse_exposure_blend: f32,
    pub b_affect_translucency: bool,
    pub b_allow_mega_lights: bool,
    pub b_mega_lights_cast_shadows: bool,
    pub volumetric_scattering_intensity: f32,
    pub specular_scale: f32,
    pub diffuse_scale: f32,
    pub particle_light_id: i32,
    pub source_primitive_id: i32,
}

/// Per-view position payload matching Unreal's `FSimpleLightPerViewEntry`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FSimpleLightPerViewEntry {
    pub position: FVector,
}

/// Combined light entry matching `FNiagaraRendererLights::SimpleLightData`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FSimpleLightData {
    pub light_entry: FSimpleLightEntry,
    pub per_view_entry: FSimpleLightPerViewEntry,
}

/// Output container matching `FSimpleLightArray`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FSimpleLightArray {
    pub instance_data: Vec<FSimpleLightEntry>,
    pub per_view_data: Vec<FSimpleLightPerViewEntry>,
}

/// Dynamic render packet holding lights extracted from an emitter frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNiagaraDynamicDataLights {
    pub light_array: Vec<FSimpleLightData>,
}

/// Primitive view relevance flags emitted by `FNiagaraRendererLights`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FLightViewRelevance {
    pub b_draw_relevance: bool,
    pub b_shadow_relevance: bool,
    pub b_dynamic_relevance: bool,
    pub b_opaque: bool,
    pub b_has_simple_lights: bool,
}

/// Compute owner scale multiplier according to `mode` matching UE `NiagaraRendererLightsPrivate`.
pub fn get_owner_radius_scale(
    mode: ENiagaraLightRadiusOwnerScaleMode,
    owner_scale: FVector,
) -> f32 {
    let abs = [
        owner_scale[0].abs(),
        owner_scale[1].abs(),
        owner_scale[2].abs(),
    ];
    match mode {
        ENiagaraLightRadiusOwnerScaleMode::XAxis => abs[0] as f32,
        ENiagaraLightRadiusOwnerScaleMode::AverageXY => ((abs[0] + abs[1]) * 0.5) as f32,
        ENiagaraLightRadiusOwnerScaleMode::MaxAxis => abs[0].max(abs[1]).max(abs[2]) as f32,
        ENiagaraLightRadiusOwnerScaleMode::None => 1.0,
    }
}

/// Renderer generating dynamic simple lights from Niagara emitter particles.
#[derive(Clone, Debug)]
pub struct FNiagaraRendererLights {
    pub b_has_lights: bool,
    pub b_renderer_enabled: bool,
    pub dynamic_data_render: Option<FNiagaraDynamicDataLights>,
}

impl Default for FNiagaraRendererLights {
    /// Construct an enabled particle light renderer.
    fn default() -> Self {
        Self {
            b_has_lights: true,
            b_renderer_enabled: true,
            dynamic_data_render: None,
        }
    }
}

impl FNiagaraRendererLights {
    /// Construct a particle light renderer.
    pub fn new() -> Self {
        Self::default()
    }

    /// Report view relevance flags matching `FNiagaraRendererLights::GetViewRelevance`.
    pub fn get_view_relevance(&self) -> FLightViewRelevance {
        FLightViewRelevance {
            b_draw_relevance: self.b_has_lights,
            b_shadow_relevance: false,
            b_dynamic_relevance: false,
            b_opaque: false,
            b_has_simple_lights: self.b_has_lights,
        }
    }

    /// Generate light dynamic data from a simulation `FNiagaraDataBuffer` (particles or emitter mode).
    pub fn generate_dynamic_data(
        &self,
        properties: &UNiagaraLightRendererProperties,
        data: Option<&FNiagaraDataBuffer>,
        sim_to_world: FTransform,
        owner_transform: FTransform,
        default_inverse_exposure_blend: f32,
        source_primitive_id: i32,
    ) -> Option<FNiagaraDynamicDataLights> {
        if !self.b_has_lights || !properties.b_enabled {
            return None;
        }
        let inverse_exposure_blend = if properties.b_override_inverse_exposure_blend {
            properties.inverse_exposure_blend
        } else {
            default_inverse_exposure_blend
        };
        let radius_scale = properties.radius_scale
            * get_owner_radius_scale(properties.radius_owner_scale_mode, owner_transform.scale);
        let mut out = FNiagaraDynamicDataLights::default();
        if properties.source_mode == ENiagaraRendererSourceDataMode::Particles {
            let buffer = data?;
            if buffer.compiled_data.sim_target != ENiagaraSimTarget::CPUSim {
                return None;
            }
            let n = buffer.get_num_instances() as usize;
            let acc = FParticleLightAccessors::from_buffer(buffer, properties);
            for idx in 0..n {
                let vis_tag = acc.vis_tag(idx, properties.renderer_visibility);
                let enabled = acc.enabled(idx, true);
                let radius = acc.radius(idx, properties.default_radius) * radius_scale;
                if enabled && vis_tag == properties.renderer_visibility && radius > 0.0 {
                    let color = acc.color(idx, properties.default_color);
                    let pos = acc.position(idx, [0.0, 0.0, 0.0]);
                    out.light_array.push(build_light_entry(
                        properties,
                        sim_to_world,
                        pos,
                        color,
                        radius,
                        acc.exponent(idx, properties.default_exponent),
                        acc.scattering(idx, properties.default_volumetric_scattering),
                        acc.specular_scale(idx, properties.specular_scale),
                        acc.diffuse_scale(idx, properties.diffuse_scale),
                        acc.light_id(idx, -1),
                        inverse_exposure_blend,
                        source_primitive_id,
                    ));
                }
            }
        } else {
            let radius = properties.default_radius * radius_scale;
            if radius > 0.0 {
                out.light_array.push(build_light_entry(
                    properties,
                    sim_to_world,
                    [0.0, 0.0, 0.0],
                    properties.default_color,
                    radius,
                    properties.default_exponent,
                    properties.default_volumetric_scattering,
                    properties.specular_scale,
                    properties.diffuse_scale,
                    0,
                    inverse_exposure_blend,
                    source_primitive_id,
                ));
            }
        }
        Some(out)
    }

    /// Generate light entries directly from stateless or burst `FParticle` slices.
    pub fn generate_from_particles(
        &self,
        properties: &UNiagaraLightRendererProperties,
        particles: &[FParticle],
        owner_transform: FTransform,
        default_inverse_exposure_blend: f32,
        source_primitive_id: i32,
    ) -> Option<FNiagaraDynamicDataLights> {
        if !self.b_has_lights || !properties.b_enabled {
            return None;
        }
        let inverse_exposure_blend = if properties.b_override_inverse_exposure_blend {
            properties.inverse_exposure_blend
        } else {
            default_inverse_exposure_blend
        };
        let radius_scale = properties.radius_scale
            * get_owner_radius_scale(properties.radius_owner_scale_mode, owner_transform.scale);
        let radius = properties.default_radius * radius_scale;
        if radius <= 0.0 {
            return Some(FNiagaraDynamicDataLights::default());
        }
        let mut out = FNiagaraDynamicDataLights::default();
        for (idx, p) in particles.iter().enumerate() {
            out.light_array.push(build_light_entry(
                properties,
                FTransform::identity(),
                p.position,
                p.color,
                radius,
                properties.default_exponent,
                properties.default_volumetric_scattering,
                properties.specular_scale,
                properties.diffuse_scale,
                idx as i32,
                inverse_exposure_blend,
                source_primitive_id,
            ));
        }
        Some(out)
    }

    /// Append cached render lights into `out_particle_lights`.
    pub fn gather_simple_lights(&self, out_particle_lights: &mut FSimpleLightArray) {
        if !self.b_renderer_enabled {
            return;
        }
        if let Some(dynamic_data) = &self.dynamic_data_render {
            let extra = dynamic_data.light_array.len();
            out_particle_lights.instance_data.reserve(extra);
            out_particle_lights.per_view_data.reserve(extra);
            for data in &dynamic_data.light_array {
                out_particle_lights.per_view_data.push(data.per_view_entry);
                out_particle_lights.instance_data.push(data.light_entry);
            }
        }
    }
}

/// Assemble one light payload entry using UE falloff and alpha-brightness rules.
#[allow(clippy::too_many_arguments)]
fn build_light_entry(
    properties: &UNiagaraLightRendererProperties,
    sim_to_world: FTransform,
    sim_pos: [f32; 3],
    color: [f32; 4],
    radius: f32,
    exponent: f32,
    volumetric_scattering_intensity: f32,
    specular_scale: f32,
    diffuse_scale: f32,
    particle_light_id: i32,
    inverse_exposure_blend: f32,
    source_primitive_id: i32,
) -> FSimpleLightData {
    let brightness = if properties.b_alpha_scales_brightness {
        color[3]
    } else {
        1.0
    };
    let world_pos =
        sim_to_world.position([sim_pos[0] as f64, sim_pos[1] as f64, sim_pos[2] as f64]);
    FSimpleLightData {
        light_entry: FSimpleLightEntry {
            color: [
                color[0] * brightness + properties.color_add[0],
                color[1] * brightness + properties.color_add[1],
                color[2] * brightness + properties.color_add[2],
            ],
            radius,
            exponent: if properties.b_use_inverse_squared_falloff {
                0.0
            } else {
                exponent
            },
            inverse_exposure_blend,
            b_affect_translucency: properties.b_affects_translucency,
            b_allow_mega_lights: properties.b_allow_mega_lights,
            b_mega_lights_cast_shadows: properties.b_mega_lights_cast_shadows,
            volumetric_scattering_intensity,
            specular_scale,
            diffuse_scale,
            particle_light_id,
            source_primitive_id,
        },
        per_view_entry: FSimpleLightPerViewEntry {
            position: world_pos,
        },
    }
}

struct FParticleLightAccessors<'a> {
    buffer: &'a FNiagaraDataBuffer,
    pos_comp: Option<usize>,
    color_comp: Option<usize>,
    radius_comp: Option<usize>,
    exponent_comp: Option<usize>,
    scattering_comp: Option<usize>,
    enabled_comp: Option<usize>,
    vis_tag_comp: Option<usize>,
    specular_comp: Option<usize>,
    diffuse_comp: Option<usize>,
    id_comp: Option<usize>,
}

impl<'a> FParticleLightAccessors<'a> {
    /// Resolve float and int component offsets for all light attribute bindings.
    fn from_buffer(
        buffer: &'a FNiagaraDataBuffer,
        props: &UNiagaraLightRendererProperties,
    ) -> Self {
        let mut acc = Self {
            buffer,
            pos_comp: None,
            color_comp: None,
            radius_comp: None,
            exponent_comp: None,
            scattering_comp: None,
            enabled_comp: None,
            vis_tag_comp: None,
            specular_comp: None,
            diffuse_comp: None,
            id_comp: None,
        };
        let compiled = &buffer.compiled_data;
        for (i, var) in compiled.variables.iter().enumerate() {
            let Some(layout) = compiled.variable_layouts.get(i) else {
                continue;
            };
            let num_f = layout.get_num_float_components();
            let num_i = layout.get_num_int32_components();
            let f_opt = (num_f > 0).then_some(layout.get_float_component_start() as usize);
            let i_opt = (num_i > 0).then_some(layout.get_int32_component_start() as usize);
            if var.name == props.position_binding {
                acc.pos_comp = f_opt;
            } else if var.name == props.color_binding {
                acc.color_comp = f_opt;
            } else if var.name == props.radius_binding {
                acc.radius_comp = f_opt;
            } else if var.name == props.exponent_binding {
                acc.exponent_comp = f_opt;
            } else if var.name == props.scattering_binding {
                acc.scattering_comp = f_opt;
            } else if var.name == props.specular_scale_binding {
                acc.specular_comp = f_opt;
            } else if var.name == props.diffuse_scale_binding {
                acc.diffuse_comp = f_opt;
            } else if var.name == props.enabled_binding {
                acc.enabled_comp = i_opt;
            } else if var.name == props.visibility_tag_binding {
                acc.vis_tag_comp = i_opt;
            } else if var.name == props.light_id_binding {
                acc.id_comp = i_opt;
            }
        }
        acc
    }

    /// Read one scalar float particle attribute or fall back to `default`.
    fn float_or(&self, comp: Option<usize>, idx: usize, default: f32) -> f32 {
        comp.and_then(|c| self.buffer.get_float_component(c))
            .and_then(|slice| slice.get(idx))
            .copied()
            .map(f32::from_bits)
            .unwrap_or(default)
    }

    /// Read one 3D position attribute or fall back to `default`.
    fn position(&self, idx: usize, default: [f32; 3]) -> [f32; 3] {
        let Some(c) = self.pos_comp else {
            return default;
        };
        [
            self.float_or(Some(c), idx, default[0]),
            self.float_or(Some(c + 1), idx, default[1]),
            self.float_or(Some(c + 2), idx, default[2]),
        ]
    }

    /// Read one 4-component color attribute or fall back to `default`.
    fn color(&self, idx: usize, default: [f32; 4]) -> [f32; 4] {
        let Some(c) = self.color_comp else {
            return default;
        };
        [
            self.float_or(Some(c), idx, default[0]),
            self.float_or(Some(c + 1), idx, default[1]),
            self.float_or(Some(c + 2), idx, default[2]),
            self.float_or(Some(c + 3), idx, default[3]),
        ]
    }

    /// Read particle light radius or default.
    fn radius(&self, idx: usize, default: f32) -> f32 {
        self.float_or(self.radius_comp, idx, default)
    }

    /// Read particle light falloff exponent or default.
    fn exponent(&self, idx: usize, default: f32) -> f32 {
        self.float_or(self.exponent_comp, idx, default)
    }

    /// Read volumetric scattering intensity or default.
    fn scattering(&self, idx: usize, default: f32) -> f32 {
        self.float_or(self.scattering_comp, idx, default)
    }

    /// Read specular scale or default.
    fn specular_scale(&self, idx: usize, default: f32) -> f32 {
        self.float_or(self.specular_comp, idx, default)
    }

    /// Read diffuse scale or default.
    fn diffuse_scale(&self, idx: usize, default: f32) -> f32 {
        self.float_or(self.diffuse_comp, idx, default)
    }

    /// Read an int32 particle attribute or fall back to `default`.
    fn int_or(&self, comp: Option<usize>, idx: usize, default: i32) -> i32 {
        comp.and_then(|c| self.buffer.get_int32_component(c))
            .and_then(|slice| slice.get(idx))
            .copied()
            .map(|w| w as i32)
            .unwrap_or(default)
    }

    /// Read Niagara boolean rendering enable word (`-1` true / `0` false in Niagara convention).
    fn enabled(&self, idx: usize, default: bool) -> bool {
        let fallback = if default { -1 } else { 0 };
        self.int_or(self.enabled_comp, idx, fallback) != 0
    }

    /// Read visibility tag integer or default.
    fn vis_tag(&self, idx: usize, default: i32) -> i32 {
        self.int_or(self.vis_tag_comp, idx, default)
    }

    /// Read persistent particle light identifier or default.
    fn light_id(&self, idx: usize, default: i32) -> i32 {
        self.int_or(self.id_comp, idx, default)
    }
}
