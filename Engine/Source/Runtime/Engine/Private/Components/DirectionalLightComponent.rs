use core_uobject::property::FPropertyTag;
use ue_core::color::FLinearColor;
use ue_core::transform::FQuat;

#[derive(Clone, Debug, PartialEq, core_uobject_macros::UClass)]
pub struct UDirectionalLightComponent {
    pub owner: usize,
    pub direction: [f32; 3],
    pub intensity: f32,
    pub indirect_lighting_intensity: f32,
    pub volumetric_scattering_intensity: f32,
    pub color: [f32; 3],
    pub temperature: f32,
    pub use_temperature: bool,
    pub cast_shadows: bool,
    pub visible: bool,
    pub affects_world: bool,
    pub atmosphere_sun_light: bool,
    pub atmosphere_sun_light_index: i32,
    pub source_angle: f32,
    pub atmosphere_sun_disk_color_scale: [f32; 3],
    pub movable: bool,
    pub dynamic_shadow_distance_movable_light: f32,
    pub dynamic_shadow_distance_stationary_light: f32,
    pub dynamic_shadow_cascades: u32,
    pub cascade_distribution_exponent: f32,
    pub cascade_transition_fraction: f32,
    pub shadow_distance_fadeout_fraction: f32,
    pub shadow_cascade_bias_distribution: f32,
    pub shadow_bias: f32,
    pub shadow_slope_bias: f32,
    pub shadow_sharpen: f32,
    pub shadow_amount: f32,
}

impl UDirectionalLightComponent {
    /// Resolve the light root of the external actor identified by its partition GUID.
    pub fn read(
        bytes: &[u8],
        guid: [u32; 4],
        owner: usize,
        rotation: FQuat,
    ) -> Result<Self, String> {
        let package = core_uobject::package::FPackage::read(bytes)
            .map_err(|e| format!("Directional light package: {e}"))?;
        let fields = crate::AActor::root_fields_in(
            &package,
            bytes,
            guid,
            "DirectionalLight",
            "DirectionalLightComponent",
        )
        .map_err(|e| format!("Light root failed: {e}"))?;
        Self::from_package(&package, &fields, owner, rotation)
            .map_err(|e| format!("Invalid directional light: {e}"))
    }

    /// Resolve the mobility enum against the package owning this component.
    pub(crate) fn from_package(
        package: &core_uobject::package::FPackage,
        fields: &[FPropertyTag<'_>],
        owner: usize,
        rotation: FQuat,
    ) -> Result<Self, String> {
        let mut light = Self::from_fields(fields, owner, rotation)
            .map_err(|e| format!("Directional light fields: {e}"))?;
        if let Some(field) = fields.iter().find(|tag| tag.name == "Mobility") {
            let name = package
                .names
                .resolve(&mut ue_core::archive::FArchive::new(field.data))
                .map_err(|e| format!("Directional mobility: {e}"))?;
            light.movable = name.rsplit("::").next() == Some("Movable");
        }
        Ok(light)
    }

    /// Combine inherited light defaults with serialized component overrides and world rotation.
    pub fn from_fields(
        fields: &[FPropertyTag<'_>],
        owner: usize,
        rotation: FQuat,
    ) -> Result<Self, String> {
        let mut light = Self {
            owner,
            direction: rotation.rotate([-1., 0., 0.]).map(|x| x as f32),
            intensity: 10.,
            indirect_lighting_intensity: 1.,
            volumetric_scattering_intensity: 1.,
            temperature: 6500.,
            use_temperature: false,
            color: [1.; 3],
            cast_shadows: true,
            visible: true,
            affects_world: true,
            atmosphere_sun_light: true,
            atmosphere_sun_light_index: 0,
            source_angle: 0.5357,
            atmosphere_sun_disk_color_scale: [1.; 3],
            movable: false,
            dynamic_shadow_distance_movable_light: 40000.,
            dynamic_shadow_distance_stationary_light: 0.,
            dynamic_shadow_cascades: 4,
            cascade_distribution_exponent: 3.,
            cascade_transition_fraction: 0.1,
            shadow_distance_fadeout_fraction: 0.1,
            shadow_cascade_bias_distribution: 1.,
            shadow_bias: 0.5,
            shadow_slope_bias: 0.5,
            shadow_sharpen: 0.,
            shadow_amount: 1.,
        };
        for field in fields {
            let name = field.name.as_str();
            let kind = field.types.first().map(String::as_str);
            match name {
                "Intensity"
                | "Temperature"
                | "LightSourceAngle"
                | "IndirectLightingIntensity"
                | "VolumetricScatteringIntensity" => {
                    if kind != Some("FloatProperty") {
                        return Err(format!("Expected float {name}"));
                    }
                    let value = f32::from_le_bytes(
                        field
                            .data
                            .try_into()
                            .map_err(|e| format!("Invalid {name} bytes: {e}"))?,
                    );
                    if !value.is_finite() {
                        return Err(format!("Non-finite {name}"));
                    }
                    if name == "Intensity" {
                        light.intensity = value;
                    } else if name == "VolumetricScatteringIntensity" {
                        light.volumetric_scattering_intensity = value.max(0.);
                    } else if name == "IndirectLightingIntensity" {
                        light.indirect_lighting_intensity = value;
                    } else if name == "LightSourceAngle" {
                        light.source_angle = value;
                    } else {
                        light.temperature = value;
                    }
                }
                "DynamicShadowCascades" => {
                    if kind != Some("IntProperty") {
                        return Err(format!("Expected integer {name}"));
                    }
                    let value = i32::from_le_bytes(
                        field
                            .data
                            .try_into()
                            .map_err(|e| format!("Cascade count: {e}"))?,
                    );
                    light.dynamic_shadow_cascades = value.max(0) as u32;
                }
                "DynamicShadowDistanceMovableLight"
                | "DynamicShadowDistanceStationaryLight"
                | "CascadeDistributionExponent"
                | "CascadeTransitionFraction"
                | "ShadowDistanceFadeoutFraction"
                | "ShadowCascadeBiasDistribution"
                | "ShadowBias"
                | "ShadowSlopeBias"
                | "ShadowSharpen"
                | "ShadowAmount" => {
                    light
                        .set_shadow_property(field)
                        .map_err(|e| format!("Directional shadow {name}: {e}"))?;
                }
                "AtmosphereSunDiskColorScale" => {
                    if kind != Some("StructProperty")
                        || field.types.get(1).map(String::as_str) != Some("LinearColor")
                        || field.data.len() != 16
                    {
                        return Err(format!("Expected linear color for {name}"));
                    }
                    for (component, bytes) in light
                        .atmosphere_sun_disk_color_scale
                        .iter_mut()
                        .zip(field.data.as_chunks::<4>().0)
                    {
                        let value = f32::from_le_bytes(*bytes);
                        if !value.is_finite() {
                            return Err(format!("Invalid {name} channel"));
                        }
                        *component = value;
                    }
                }
                "LightColor" => {
                    if kind != Some("StructProperty")
                        || field.types.get(1).map(String::as_str) != Some("Color")
                    {
                        return Err("Expected FColor".into());
                    }
                    let [r, g, b, _] = FLinearColor::from_bgra(
                        field
                            .data
                            .try_into()
                            .map_err(|e| format!("Invalid light color: {e}"))?,
                    )
                    .0;
                    light.color = [r, g, b];
                }
                "AtmosphereSunLightIndex" => {
                    if kind != Some("IntProperty") {
                        return Err(format!("Expected integer {name}"));
                    }
                    light.atmosphere_sun_light_index = i32::from_le_bytes(
                        field
                            .data
                            .try_into()
                            .map_err(|e| format!("Invalid {name}: {e}"))?,
                    );
                }
                "bAtmosphereSunLight"
                | "bUseTemperature"
                | "CastShadows"
                | "bVisible"
                | "bAffectsWorld" => {
                    if kind != Some("BoolProperty") || !field.data.is_empty() {
                        return Err(format!("Malformed flag {name}"));
                    }
                    let value = field.flags & 16 != 0;
                    match name {
                        "bAtmosphereSunLight" => light.atmosphere_sun_light = value,
                        "bUseTemperature" => light.use_temperature = value,
                        "CastShadows" => light.cast_shadows = value,
                        "bVisible" => light.visible = value,
                        _ => light.affects_world = value,
                    }
                }
                _ => {}
            }
        }
        Ok(light)
    }

    /// Normalize serialized shadow controls to the component's supported ranges.
    fn set_shadow_property(&mut self, field: &FPropertyTag<'_>) -> Result<(), String> {
        if field.types.first().map(String::as_str) != Some("FloatProperty") {
            return Err("Expected shadow scalar".into());
        }
        let v = f32::from_le_bytes(
            field
                .data
                .try_into()
                .map_err(|e| format!("Shadow scalar: {e}"))?,
        );
        if !v.is_finite() {
            return Err("Non-finite shadow setting".into());
        }
        match field.name.as_str() {
            "DynamicShadowDistanceMovableLight" => {
                self.dynamic_shadow_distance_movable_light = v.max(0.)
            }
            "DynamicShadowDistanceStationaryLight" => {
                self.dynamic_shadow_distance_stationary_light = v.max(0.)
            }
            "CascadeDistributionExponent" => self.cascade_distribution_exponent = v.clamp(0.1, 10.),
            "CascadeTransitionFraction" => self.cascade_transition_fraction = v.clamp(0.0001, 0.3),
            "ShadowDistanceFadeoutFraction" => {
                self.shadow_distance_fadeout_fraction = v.clamp(0., 1.)
            }
            "ShadowCascadeBiasDistribution" => {
                self.shadow_cascade_bias_distribution = v.clamp(0., 1.)
            }
            "ShadowBias" => self.shadow_bias = v.max(0.),
            "ShadowSlopeBias" => self.shadow_slope_bias = v.max(0.),
            "ShadowSharpen" => self.shadow_sharpen = v.clamp(0., 1.),
            "ShadowAmount" => self.shadow_amount = v.clamp(0., 1.),
            key => return Err(format!("Unknown shadow setting {key}")),
        }
        Ok(())
    }

    /// Resolve the outer-space disk luminance from the angular diameter and spectral scale.
    pub fn light_disk_luminance(&self) -> ([f32; 3], f32) {
        let aperture = (0.5 * self.source_angle * std::f32::consts::PI / 180.).cos();
        let solid_angle = std::f32::consts::TAU * (1. - aperture);
        let illuminance = self.irradiance();
        let radiance = if solid_angle > 0. {
            std::array::from_fn(|i| {
                self.atmosphere_sun_disk_color_scale[i] * illuminance[i] / solid_angle
            })
        } else {
            [0.; 3]
        };
        (radiance, aperture)
    }

    /// Convert the direct illuminance to linear RGB for the renderer.
    pub fn irradiance(&self) -> [f32; 3] {
        if !self.visible || !self.affects_world {
            return [0.; 3];
        }
        let tint = if self.use_temperature {
            FLinearColor::from_temperature(self.temperature).0
        } else {
            [1.; 4]
        };
        std::array::from_fn(|i| self.color[i] * tint[i] * self.intensity.max(0.))
    }
}
