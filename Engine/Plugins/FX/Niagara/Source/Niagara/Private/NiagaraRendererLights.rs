use crate::FParticle;
use crate::compiled_data::ENiagaraSimTarget;
use crate::data_set_accessor::{
    FNiagaraDataSetAccessor, FNiagaraDataSetAccessorInt32, FNiagaraDataSetReaderFloat,
    FNiagaraDataSetReaderInt32,
};
use crate::dataset::FNiagaraDataBuffer;
use crate::niagara_light_renderer_properties::{
    ENiagaraLightRadiusOwnerScaleMode, ENiagaraRendererSourceDataMode,
    UNiagaraLightRendererProperties,
};
use ue_core::transform::FTransform;

/// Per-light shading and falloff payload matching `FSimpleLightEntry`.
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

/// View-space world position payload matching `FSimpleLightPerViewEntry`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FSimpleLightPerViewEntry {
    pub position: [f64; 3],
}

/// Combined light entry matching `FNiagaraRendererLights::SimpleLightData`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FSimpleLightData {
    pub light_entry: FSimpleLightEntry,
    pub per_view_entry: FSimpleLightPerViewEntry,
}

/// Dynamic render-thread light list matching `FNiagaraDynamicDataLights`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNiagaraDynamicDataLights {
    pub light_array: Vec<FSimpleLightData>,
}

/// Aggregate view light array matching UE's `FSimpleLightArray`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FSimpleLightArray {
    pub instance_data: Vec<FSimpleLightEntry>,
    pub per_view_data: Vec<FSimpleLightPerViewEntry>,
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

/// Compute owner-scale multiplier on light radii matching UE's switch on `RadiusOwnerScaleMode`.
pub fn get_owner_radius_scale(
    mode: ENiagaraLightRadiusOwnerScaleMode,
    owner_scale: [f64; 3],
) -> f32 {
    let abs = [
        owner_scale[0].abs(),
        owner_scale[1].abs(),
        owner_scale[2].abs(),
    ];
    match mode {
        ENiagaraLightRadiusOwnerScaleMode::None => 1.0,
        ENiagaraLightRadiusOwnerScaleMode::XAxis => abs[0] as f32,
        ENiagaraLightRadiusOwnerScaleMode::AverageXY => ((abs[0] + abs[1]) * 0.5) as f32,
        ENiagaraLightRadiusOwnerScaleMode::MaxAxis => abs[0].max(abs[1]).max(abs[2]) as f32,
    }
}

/// Niagara light emitter renderer matching `FNiagaraRendererLights`.
#[derive(Clone, Debug, PartialEq)]
pub struct FNiagaraRendererLights {
    pub b_renderer_enabled: bool,
    pub b_has_lights: bool,
    pub dynamic_data_render: Option<FNiagaraDynamicDataLights>,
}

impl Default for FNiagaraRendererLights {
    fn default() -> Self {
        Self {
            b_renderer_enabled: true,
            b_has_lights: true,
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
            let acc = FParticleLightReaders::from_buffer(buffer, properties);
            for idx in 0..n {
                let vis_tag = acc.vis_tag.get_safe(idx, properties.renderer_visibility);
                let enabled = acc.enabled.get_safe(idx, true);
                let radius = acc.radius.get_safe(idx, properties.default_radius) * radius_scale;
                if enabled && vis_tag == properties.renderer_visibility && radius > 0.0 {
                    let color = acc.color.get_safe(idx, properties.default_color);
                    let pos = acc.pos.get_safe(idx, [0.0, 0.0, 0.0]);
                    out.light_array.push(build_light_entry(
                        properties,
                        sim_to_world,
                        pos,
                        color,
                        radius,
                        acc.exponent.get_safe(idx, properties.default_exponent),
                        acc.scattering
                            .get_safe(idx, properties.default_volumetric_scattering),
                        acc.specular.get_safe(idx, properties.specular_scale),
                        acc.diffuse.get_safe(idx, properties.diffuse_scale),
                        acc.light_id.get_safe(idx, -1),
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

struct FParticleLightReaders<'a> {
    pos: FNiagaraDataSetReaderFloat<'a, [f32; 3]>,
    color: FNiagaraDataSetReaderFloat<'a, [f32; 4]>,
    radius: FNiagaraDataSetReaderFloat<'a, f32>,
    exponent: FNiagaraDataSetReaderFloat<'a, f32>,
    scattering: FNiagaraDataSetReaderFloat<'a, f32>,
    specular: FNiagaraDataSetReaderFloat<'a, f32>,
    diffuse: FNiagaraDataSetReaderFloat<'a, f32>,
    enabled: FNiagaraDataSetReaderInt32<'a, bool>,
    vis_tag: FNiagaraDataSetReaderInt32<'a, i32>,
    light_id: FNiagaraDataSetReaderInt32<'a, i32>,
}

impl<'a> FParticleLightReaders<'a> {
    /// Construct float, half-float, and int32 readers from cached properties or compiled dataset metadata.
    fn from_buffer(
        buffer: &'a FNiagaraDataBuffer,
        props: &UNiagaraLightRendererProperties,
    ) -> Self {
        let compiled = &buffer.compiled_data;
        let resolve_f3 = |acc: &FNiagaraDataSetAccessor<[f32; 3]>, name: &str| {
            let mut tmp = acc.clone();
            if !tmp.is_valid() {
                tmp.init(Some(compiled), name);
            }
            tmp.get_reader(Some(buffer))
        };
        let resolve_f4 = |acc: &FNiagaraDataSetAccessor<[f32; 4]>, name: &str| {
            let mut tmp = acc.clone();
            if !tmp.is_valid() {
                tmp.init(Some(compiled), name);
            }
            tmp.get_reader(Some(buffer))
        };
        let resolve_f1 = |acc: &FNiagaraDataSetAccessor<f32>, name: &str| {
            let mut tmp = acc.clone();
            if !tmp.is_valid() {
                tmp.init(Some(compiled), name);
            }
            tmp.get_reader(Some(buffer))
        };
        let resolve_i1 = |acc: &FNiagaraDataSetAccessorInt32<i32>, name: &str| {
            let mut tmp = acc.clone();
            if !tmp.is_valid() {
                tmp.init(Some(compiled), name);
            }
            tmp.get_reader(Some(buffer))
        };
        let mut enabled_acc = props.enabled_data_set_accessor.clone();
        if !enabled_acc.is_valid() {
            enabled_acc.init(Some(compiled), &props.enabled_binding);
        }
        Self {
            pos: resolve_f3(&props.position_data_set_accessor, &props.position_binding),
            color: resolve_f4(&props.color_data_set_accessor, &props.color_binding),
            radius: resolve_f1(&props.radius_data_set_accessor, &props.radius_binding),
            exponent: resolve_f1(&props.exponent_data_set_accessor, &props.exponent_binding),
            scattering: resolve_f1(
                &props.scattering_data_set_accessor,
                &props.scattering_binding,
            ),
            specular: resolve_f1(
                &props.specular_scale_accessor,
                &props.specular_scale_binding,
            ),
            diffuse: resolve_f1(&props.diffuse_scale_accessor, &props.diffuse_scale_binding),
            enabled: enabled_acc.get_reader(Some(buffer)),
            vis_tag: resolve_i1(
                &props.renderer_visibility_tag_accessor,
                &props.visibility_tag_binding,
            ),
            light_id: resolve_i1(&props.light_id_accessor, &props.light_id_binding),
        }
    }
}
