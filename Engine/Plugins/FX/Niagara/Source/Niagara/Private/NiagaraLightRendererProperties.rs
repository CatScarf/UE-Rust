/// How owner component scale modulates each particle light's radius.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraLightRadiusOwnerScaleMode {
    #[default]
    None,
    XAxis,
    AverageXY,
    MaxAxis,
}

/// Source dataset mode for Niagara particle renderers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraRendererSourceDataMode {
    #[default]
    Particles,
    Emitter,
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
            visibility_tag_binding: "RendererVisibilityTag".to_string(),
            specular_scale_binding: "LightSpecularScale".to_string(),
            diffuse_scale_binding: "LightDiffuseScale".to_string(),
            light_id_binding: "UniqueID".to_string(),
        }
    }
}
