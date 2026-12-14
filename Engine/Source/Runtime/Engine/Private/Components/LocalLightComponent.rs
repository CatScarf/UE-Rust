use core_uobject::property::FPropertyTag;
use ue_core::transform::FTransform;

#[derive(Clone, Debug, PartialEq, core_uobject_macros::UClass)]
pub struct ULocalLightComponent {
    pub owner: usize,
    pub attenuation_radius: f32,
    pub source_radius: f32,
    pub source_length: f32,
    pub cone_angles: Option<[f32; 2]>,
    pub visible: bool,
}

impl ULocalLightComponent {
    /// Resolve the native point or spot root of a partition actor.
    pub fn read(bytes: &[u8], guid: [u32; 4], owner: usize, class: &str) -> Result<Self, String> {
        let component = match class {
            "PointLight" => "PointLightComponent",
            "SpotLight" => "SpotLightComponent",
            _ => return Err(format!("Unsupported local light {class}")),
        };
        let fields = crate::AActor::root_fields(bytes, guid, class, component)
            .map_err(|e| format!("Resolve {component}: {e}"))?;
        Self::from_fields(owner, class == "SpotLight", &fields)
            .map_err(|e| format!("Decode {component}: {e}"))
    }

    /// Apply inherited attenuation, source dimensions and cone angle overrides.
    pub fn from_fields(
        owner: usize,
        spot: bool,
        fields: &[FPropertyTag<'_>],
    ) -> Result<Self, String> {
        let mut light = Self {
            owner,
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
                "bVisible" => {
                    if kind != Some("BoolProperty") || !field.data.is_empty() {
                        return Err("Invalid light visibility".into());
                    }
                    light.visible = field.flags & 16 != 0;
                    continue;
                }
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
