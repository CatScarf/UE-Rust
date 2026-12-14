pub use crate::light_units::ELightUnits;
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
    pub visible: bool,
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
        let mut light = Self::from_fields(owner, class == "SpotLight", fields)
            .map_err(|e| format!("Decode {class}: {e}"))?;
        for field in fields
            .iter()
            .filter(|f| matches!(f.name.as_str(), "Mobility" | "IntensityUnits"))
        {
            let value = package
                .names
                .resolve(&mut ue_core::archive::FArchive::new(field.data))
                .map_err(|e| format!("Read light {}: {e}", field.name))?;
            let name = value.rsplit("::").next().unwrap_or_default();
            if field.name == "Mobility" {
                light.movable = name == "Movable";
            } else {
                light.units =
                    ELightUnits::parse(name).map_err(|e| format!("Local light units: {e}"))?;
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
            visible: true,
        };
        for field in fields {
            let name = field.name.as_str();
            let kind = field.types.first().map(String::as_str);
            let dest = match name {
                "bVisible" | "bUseInverseSquaredFalloff" => {
                    if kind != Some("BoolProperty") || !field.data.is_empty() {
                        return Err(format!("Invalid light flag {name}"));
                    }
                    let on = field.flags & 16 != 0;
                    if name == "bVisible" {
                        light.visible = on;
                    } else {
                        light.inverse_squared = on;
                    }
                    continue;
                }
                "Intensity" => &mut light.intensity,
                "LightFalloffExponent" => &mut light.falloff_exponent,
                "AttenuationRadius" => &mut light.attenuation_radius,
                "SourceRadius" => &mut light.source_radius,
                "SourceLength" => &mut light.source_length,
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

    /// Draw in unscaled light space so actor scale never stretches the attenuation volume.
    pub fn wire(&self, mut pose: FTransform, mut emit: impl FnMut([f32; 3], [f32; 3], u32)) {
        use crate::primitive_drawing as draw;
        pose.scale = [1.; 3];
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
