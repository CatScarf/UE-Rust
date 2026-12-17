pub use crate::light_units::ELightUnits;
pub use crate::rect_light::FRectLightSettings;
use core_uobject::property::FPropertyTag;
use ue_core::transform::FTransform;

#[derive(Clone, Debug, PartialEq, core_uobject_macros::UClass)]
pub struct ULocalLightComponent {
    pub owner: usize,
    pub intensity: f32,
    pub units: ELightUnits,
    pub inverse_squared: bool,
    pub falloff_exponent: f32,
    pub movable: bool,
    pub attenuation_radius: f32,
    pub source_radius: f32,
    pub source_length: f32,
    pub cone_angles: Option<[f32; 2]>,
    pub rect: Option<FRectLightSettings>,
    pub ies_profile: Option<String>,
    pub use_ies_brightness: bool,
    pub ies_brightness_scale: f32,
    pub ies_brightness: Option<f32>,
    pub ies_multiplier: f32,
    pub light_function_material: Option<String>,
    pub light_function_scale: [f32; 3],
    pub light_function_fade_distance: f32,
    pub light_function_disabled_brightness: f32,
    pub visible: bool,
    pub affects_world: bool,
    pub cast_shadows: bool,
    pub shadow_resolution_scale: f32,
    pub shadow_bias: f32,
    pub shadow_slope_bias: f32,
    pub shadow_sharpen: f32,
    pub indirect_lighting_intensity: f32,
    pub volumetric_scattering_intensity: f32,
    pub color: [f32; 3],
    pub temperature: f32,
    pub use_temperature: bool,
    pub relative: FTransform,
    pub component_name: Option<String>,
}

impl ULocalLightComponent {
    /// Read a scalar in Details display order, excluding cone angles on point lights.
    pub fn scalar(&self, property: usize) -> Option<f32> {
        match property {
            0 => Some(self.intensity),
            1 => Some(self.attenuation_radius),
            2 => Some(self.source_radius),
            3 => Some(self.source_length),
            4 | 5 => Some(self.cone_angles?[property - 4]),
            _ => None,
        }
    }

    /// Apply a property edit and preserve the edited side of a crossing cone angle pair.
    pub fn set_scalar(&mut self, property: usize, value: f32) -> Result<(), String> {
        if !value.is_finite() {
            return Err(format!("Invalid light value {value}"));
        }
        match property {
            0 => self.intensity = value,
            1 => self.attenuation_radius = value,
            2 => self.source_radius = value.min(10000.),
            3 => self.source_length = value,
            4 | 5 => {
                let angles = self.cone_angles.as_mut().ok_or("Point light has no cone")?;
                if property == 4 {
                    *angles = [value, angles[1].max(value)];
                } else {
                    *angles = [angles[0].min(value), value];
                }
            }
            _ => return Err(format!("Unknown light property {property}")),
        }
        Ok(())
    }

    /// Resolve the native point or spot root of a partition actor.
    pub fn read(bytes: &[u8], guid: [u32; 4], owner: usize, class: &str) -> Result<Self, String> {
        let component = match class {
            "PointLight" => "PointLightComponent",
            "SpotLight" => "SpotLightComponent",
            "RectLight" => "RectLightComponent",
            _ => return Err(format!("Unsupported local light {class}")),
        };
        let package = core_uobject::package::FPackage::read(bytes)
            .map_err(|e| format!("Local light package: {e}"))?;
        let fields = crate::AActor::root_fields_in(&package, bytes, guid, class, component)
            .map_err(|e| format!("Resolve {component}: {e}"))?;
        Self::from_package(&package, owner, class, &fields)
            .map_err(|e| format!("Decode {component}: {e}"))
    }

    /// Resolve name-valued units against the light's owning package.
    pub(crate) fn from_package(
        package: &core_uobject::package::FPackage,
        owner: usize,
        class: &str,
        fields: &[FPropertyTag<'_>],
    ) -> Result<Self, String> {
        let mut light = Self::from_fields_class(owner, class, fields)
            .map_err(|e| format!("Decode {class}: {e}"))?;
        for field in fields {
            match field.name.as_str() {
                "Mobility" | "IntensityUnits" => {
                    let value = package
                        .names
                        .resolve(&mut ue_core::archive::FArchive::new(field.data))
                        .map_err(|e| format!("Read light {}: {e}", field.name))?;
                    let name = value.rsplit("::").next().unwrap_or_default();
                    if field.name == "Mobility" {
                        light.movable = name == "Movable";
                    } else {
                        light.units = ELightUnits::parse(name)
                            .map_err(|e| format!("Local light units: {e}"))?;
                    }
                }
                "IESTexture" | "LightFunctionMaterial" => {
                    let index = field
                        .object_index()
                        .map_err(|e| format!("Read light {}: {e}", field.name))?;
                    let target = package
                        .imported_package(index)
                        .map_err(|e| format!("Resolve light {}: {e}", field.name))?
                        .map(str::to_owned);
                    if field.name == "IESTexture" {
                        light.ies_profile = target;
                    } else {
                        light.light_function_material = target;
                    }
                }
                _ => {}
            }
        }
        if let Some(rect) = &mut light.rect {
            let ver = package.summary.fortnite_main.unwrap_or(-1);
            if ver < 203 && light.units == ELightUnits::EV {
                rect.broken_ev_math = true;
            }
            if ver < 277 {
                rect.legacy_doubling = true;
            }
        }
        Ok(light)
    }

    /// Apply inherited attenuation, source dimensions and cone angle overrides.
    pub fn from_fields(
        owner: usize,
        spot: bool,
        fields: &[FPropertyTag<'_>],
    ) -> Result<Self, String> {
        let class = if spot {
            "SpotLightComponent"
        } else {
            "PointLightComponent"
        };
        Self::from_fields_class(owner, class, fields)
    }

    /// Apply native defaults for point, spot or rectangular light classes before overrides.
    pub fn from_fields_class(
        owner: usize,
        class: &str,
        fields: &[FPropertyTag<'_>],
    ) -> Result<Self, String> {
        let spot = matches!(class, "SpotLight" | "SpotLightComponent");
        let rect = matches!(class, "RectLight" | "RectLightComponent");
        let mut light = Self {
            owner,
            intensity: 5000.,
            units: ELightUnits::Unitless,
            inverse_squared: true,
            falloff_exponent: 8.,
            movable: false,
            attenuation_radius: 1000.,
            source_radius: 0.,
            source_length: 0.,
            cone_angles: spot.then_some([0., 44.]),
            rect: rect.then(FRectLightSettings::default),
            ies_profile: None,
            use_ies_brightness: false,
            ies_brightness_scale: 1.,
            ies_brightness: None,
            ies_multiplier: 1.,
            light_function_material: None,
            light_function_scale: [1024.; 3],
            light_function_fade_distance: 100_000.,
            light_function_disabled_brightness: 0.5,
            visible: true,
            affects_world: true,
            cast_shadows: true,
            shadow_resolution_scale: 1.,
            shadow_bias: 0.5,
            shadow_slope_bias: 0.5,
            shadow_sharpen: 0.,
            indirect_lighting_intensity: 1.,
            volumetric_scattering_intensity: 1.,
            color: [1.; 3],
            temperature: 6500.,
            use_temperature: false,
            relative: FTransform::identity(),
            component_name: None,
        };
        for field in fields {
            let name = field.name.as_str();
            let kind = field.types.first().map(String::as_str);
            let dest = match name {
                "LightColor" => {
                    let bgra = field
                        .data
                        .try_into()
                        .map_err(|e| format!("Local light color: {e}"))?;
                    let [r, g, b, _] = ue_core::color::FLinearColor::from_bgra(bgra).0;
                    light.color = [r, g, b];
                    continue;
                }
                "Temperature" => &mut light.temperature,
                "VolumetricScatteringIntensity" => &mut light.volumetric_scattering_intensity,
                "IndirectLightingIntensity" => &mut light.indirect_lighting_intensity,
                "bVisible"
                | "bUseInverseSquaredFalloff"
                | "bAffectsWorld"
                | "CastShadows"
                | "bUseTemperature"
                | "bUseIESBrightness"
                | "bLightRequiresDoubling"
                | "bLightRequiresBrokenEVMath" => {
                    if kind != Some("BoolProperty") || !field.data.is_empty() {
                        return Err(format!("Invalid light flag {name}"));
                    }
                    let on = field.flags & 16 != 0;
                    match name {
                        "bVisible" => light.visible = on,
                        "bAffectsWorld" => light.affects_world = on,
                        "CastShadows" => light.cast_shadows = on,
                        "bUseTemperature" => light.use_temperature = on,
                        "bUseIESBrightness" => light.use_ies_brightness = on,
                        "bLightRequiresDoubling" => {
                            if let Some(area) = &mut light.rect {
                                area.legacy_doubling = on;
                            }
                        }
                        "bLightRequiresBrokenEVMath" => {
                            if let Some(area) = &mut light.rect {
                                area.broken_ev_math = on;
                            }
                        }
                        _ => light.inverse_squared = on,
                    }
                    continue;
                }
                "LightFunctionScale" => {
                    let scale = crate::level::ULevel::vector(
                        std::slice::from_ref(field),
                        name,
                        [1024.; 3],
                    )?;
                    light.light_function_scale = scale.map(|v| v as f32);
                    continue;
                }
                "Intensity" => &mut light.intensity,
                "ShadowResolutionScale" => &mut light.shadow_resolution_scale,
                "ShadowBias" => &mut light.shadow_bias,
                "ShadowSlopeBias" => &mut light.shadow_slope_bias,
                "ShadowSharpen" => &mut light.shadow_sharpen,
                "LightFalloffExponent" => &mut light.falloff_exponent,
                "AttenuationRadius" => &mut light.attenuation_radius,
                "SourceRadius" => &mut light.source_radius,
                "SourceLength" => &mut light.source_length,
                "IESBrightnessScale" => &mut light.ies_brightness_scale,
                "LightFunctionFadeDistance" => &mut light.light_function_fade_distance,
                "DisabledBrightness" => &mut light.light_function_disabled_brightness,
                "SourceWidth"
                | "SourceHeight"
                | "BarnDoorAngle"
                | "BarnDoorLength"
                | "LightFunctionConeAngle" => {
                    let Some(area) = &mut light.rect else {
                        continue;
                    };
                    match name {
                        "SourceWidth" => &mut area.source_width,
                        "SourceHeight" => &mut area.source_height,
                        "BarnDoorAngle" => &mut area.barn_door_angle,
                        "BarnDoorLength" => &mut area.barn_door_length,
                        _ => &mut area.light_function_cone_angle,
                    }
                }
                "InnerConeAngle" | "OuterConeAngle" => {
                    let Some(angles) = &mut light.cone_angles else {
                        continue;
                    };
                    &mut angles[usize::from(name == "OuterConeAngle")]
                }
                _ => continue,
            };
            if kind != Some("FloatProperty") {
                return Err(format!("Expected float {name}"));
            }
            let value = f32::from_le_bytes(
                field
                    .data
                    .try_into()
                    .map_err(|e| format!("Read light {name}: {e}"))?,
            );
            if !value.is_finite() {
                return Err(format!("Non-finite light {name}"));
            }
            *dest = value;
        }
        Ok(light)
    }

    /// Combine photometric intensity, sRGB tint and color temperature in linear light.
    pub fn radiance(&self) -> [f32; 3] {
        if !self.visible || !self.affects_world || self.attenuation_radius <= 0. {
            return [0.; 3];
        }
        let tint = if self.use_temperature {
            ue_core::color::FLinearColor::from_temperature(self.temperature).0
        } else {
            [1.; 4]
        };
        let energy = self.compute_light_brightness().max(0.);
        std::array::from_fn(|i| self.color[i] * energy * tint[i])
    }

    /// Pack the outer cosine and inverse penumbra width for spot attenuation.
    pub fn spot_angles(&self) -> Option<[f32; 2]> {
        let [inner, outer] = self.cone_angles?;
        let inner = inner.clamp(0., 88.9).to_radians();
        let outer = outer
            .to_radians()
            .clamp(inner + 0.001, 88.9f32.to_radians() + 0.001);
        Some([outer.cos(), (inner.cos() - outer.cos()).recip()])
    }

    /// Compose an attached light with the current actor pose before discarding scale.
    pub fn world_transform(&self, actor: FTransform) -> FTransform {
        let mut pose = actor.child(self.relative, [false; 3]);
        pose.scale = [1.; 3];
        pose
    }

    /// Draw in unscaled light space so actor scale never stretches the attenuation volume.
    pub fn wire(&self, mut pose: FTransform, mut emit: impl FnMut([f32; 3], [f32; 3], u32)) {
        use crate::primitive_drawing as draw;
        pose.scale = [1.; 3];
        if let Some(rect) = self.rect {
            rect.wire(pose, self.attenuation_radius, emit);
            return;
        }
        let radius = f64::from(self.attenuation_radius);
        if radius > 0. {
            let mut outer = |a, b| emit(a, b, 0xc8ffff);
            if let Some([inner, angle]) = self.cone_angles {
                draw::sphere_capped_cone(pose, radius, angle, &mut outer);
                if inner > 1e-4 {
                    draw::sphere_capped_cone(pose, radius, inner, |a, b| emit(a, b, 0x96c8ff));
                }
            } else {
                draw::wire_sphere_auto_sides(pose, radius, outer);
            }
        }
        if self.source_radius > 0. || self.source_length > 0. {
            let shape = crate::capsule::UCapsuleComponent {
                owner: self.owner,
                radius: self.source_radius,
                half_height: self.source_radius + 0.5 * self.source_length,
            };
            shape.wire_sides(pose, 25, |a, b| emit(a, b, 0xe7ef00));
        }
    }
}
