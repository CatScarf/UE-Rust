use crate::compiled_data::{FNiagaraDataSetCompiledData, FNiagaraTypeLayoutInfo};
use crate::data_set_accessor::{FNiagaraDataSetAccessor, FNiagaraDataSetAccessorInt32};
pub use crate::renderer_properties::ENiagaraRendererSourceDataMode;
use crate::renderer_properties::FNiagaraVariableAttributeBinding;

/// How the owner component's scale modulates each particle light's radius.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraLightRadiusOwnerScaleMode {
    #[default]
    None,
    XAxis,
    AverageXY,
    MaxAxis,
}

/// Configuration properties matching `UNiagaraLightRendererProperties`.
#[derive(Clone, Debug, PartialEq)]
pub struct UNiagaraLightRendererProperties {
    pub b_enabled: bool,
    pub b_use_inverse_squared_falloff: bool,
    pub b_affects_translucency: bool,
    pub b_alpha_scales_brightness: bool,
    pub b_override_inverse_exposure_blend: bool,
    pub b_allow_mega_lights: bool,
    pub b_mega_lights_cast_shadows: bool,
    pub source_mode: ENiagaraRendererSourceDataMode,
    pub radius_owner_scale_mode: ENiagaraLightRadiusOwnerScaleMode,
    pub radius_scale: f32,
    pub default_radius: f32,
    pub default_exponent: f32,
    pub default_color: [f32; 4],
    pub color_add: [f32; 3],
    pub inverse_exposure_blend: f32,
    pub specular_scale: f32,
    pub diffuse_scale: f32,
    pub default_volumetric_scattering: f32,
    pub renderer_visibility: i32,
    pub sort_order_hint: i32,
    pub position_binding: String,
    pub color_binding: String,
    pub radius_binding: String,
    pub exponent_binding: String,
    pub scattering_binding: String,
    pub enabled_binding: String,
    pub visibility_tag_binding: String,
    pub specular_scale_binding: String,
    pub diffuse_scale_binding: String,
    pub light_id_binding: String,
    pub position_data_set_accessor: FNiagaraDataSetAccessor<[f32; 3]>,
    pub color_data_set_accessor: FNiagaraDataSetAccessor<[f32; 4]>,
    pub radius_data_set_accessor: FNiagaraDataSetAccessor<f32>,
    pub exponent_data_set_accessor: FNiagaraDataSetAccessor<f32>,
    pub scattering_data_set_accessor: FNiagaraDataSetAccessor<f32>,
    pub enabled_data_set_accessor: FNiagaraDataSetAccessorInt32<bool>,
    pub renderer_visibility_tag_accessor: FNiagaraDataSetAccessorInt32<i32>,
    pub light_id_accessor: FNiagaraDataSetAccessorInt32<i32>,
    pub specular_scale_accessor: FNiagaraDataSetAccessor<f32>,
    pub diffuse_scale_accessor: FNiagaraDataSetAccessor<f32>,
}

impl Default for UNiagaraLightRendererProperties {
    /// Construct UE's default light renderer configuration.
    fn default() -> Self {
        Self {
            b_enabled: true,
            b_use_inverse_squared_falloff: true,
            b_affects_translucency: false,
            b_alpha_scales_brightness: false,
            b_override_inverse_exposure_blend: false,
            b_allow_mega_lights: true,
            b_mega_lights_cast_shadows: false,
            source_mode: ENiagaraRendererSourceDataMode::Particles,
            radius_owner_scale_mode: ENiagaraLightRadiusOwnerScaleMode::None,
            radius_scale: 1.0,
            default_radius: 100.0,
            default_exponent: 1.0,
            default_color: [1.0, 1.0, 1.0, 1.0],
            color_add: [0.0, 0.0, 0.0],
            inverse_exposure_blend: 0.0,
            specular_scale: 1.0,
            diffuse_scale: 1.0,
            default_volumetric_scattering: 1.0,
            renderer_visibility: 0,
            sort_order_hint: 0,
            position_binding: "Position".to_string(),
            color_binding: "Color".to_string(),
            radius_binding: "LightRadius".to_string(),
            exponent_binding: "LightExponent".to_string(),
            scattering_binding: "LightVolumetricScattering".to_string(),
            enabled_binding: "LightRenderingEnabled".to_string(),
            visibility_tag_binding: "VisibilityTag".to_string(),
            specular_scale_binding: "LightSpecularScale".to_string(),
            diffuse_scale_binding: "LightDiffuseScale".to_string(),
            light_id_binding: "UniqueID".to_string(),
            position_data_set_accessor: FNiagaraDataSetAccessor::default(),
            color_data_set_accessor: FNiagaraDataSetAccessor::default(),
            radius_data_set_accessor: FNiagaraDataSetAccessor::default(),
            exponent_data_set_accessor: FNiagaraDataSetAccessor::default(),
            scattering_data_set_accessor: FNiagaraDataSetAccessor::default(),
            enabled_data_set_accessor: FNiagaraDataSetAccessorInt32::default(),
            renderer_visibility_tag_accessor: FNiagaraDataSetAccessorInt32::default(),
            light_id_accessor: FNiagaraDataSetAccessorInt32::default(),
            specular_scale_accessor: FNiagaraDataSetAccessor::default(),
            diffuse_scale_accessor: FNiagaraDataSetAccessor::default(),
        }
    }
}

impl UNiagaraLightRendererProperties {
    /// Resolve all dataset accessors against `compiled_data` matching `CacheFromCompiledData`.
    pub fn cache_from_compiled_data(
        &mut self,
        compiled_data: Option<&FNiagaraDataSetCompiledData>,
    ) {
        if self.source_mode == ENiagaraRendererSourceDataMode::Particles {
            self.position_data_set_accessor
                .init(compiled_data, &self.position_binding);
            self.color_data_set_accessor
                .init(compiled_data, &self.color_binding);
            self.radius_data_set_accessor
                .init(compiled_data, &self.radius_binding);
            self.exponent_data_set_accessor
                .init(compiled_data, &self.exponent_binding);
            self.scattering_data_set_accessor
                .init(compiled_data, &self.scattering_binding);
            self.enabled_data_set_accessor
                .init(compiled_data, &self.enabled_binding);
            self.renderer_visibility_tag_accessor
                .init(compiled_data, &self.visibility_tag_binding);
            self.specular_scale_accessor
                .init(compiled_data, &self.specular_scale_binding);
            self.diffuse_scale_accessor
                .init(compiled_data, &self.diffuse_scale_binding);
        } else {
            self.position_data_set_accessor.init(None, "");
            self.color_data_set_accessor.init(None, "");
            self.radius_data_set_accessor.init(None, "");
            self.exponent_data_set_accessor.init(None, "");
            self.scattering_data_set_accessor.init(None, "");
            self.enabled_data_set_accessor.init(None, "");
            self.renderer_visibility_tag_accessor.init(None, "");
            self.specular_scale_accessor.init(None, "");
            self.diffuse_scale_accessor.init(None, "");
        }
        self.light_id_accessor
            .init(compiled_data, &self.light_id_binding);
    }

    /// Return structured `FNiagaraVariableAttributeBinding` descriptors matching UE 6 defaults.
    pub fn radius_attribute_binding(&self) -> FNiagaraVariableAttributeBinding {
        FNiagaraVariableAttributeBinding::new_particle(
            &self.radius_binding,
            "float",
            FNiagaraTypeLayoutInfo {
                float_components: 1,
                ..Default::default()
            },
        )
    }
}
