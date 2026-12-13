use core_uobject::property::FPropertyTag;
use ue_core::color::FLinearColor;
use ue_core::transform::FQuat;

#[derive(Clone, Debug, PartialEq, core_uobject_macros::UClass)]
pub struct UDirectionalLightComponent {
    pub owner: usize,
    pub direction: [f32; 3],
    pub intensity: f32,
    pub indirect_lighting_intensity: f32,
    pub color: [f32; 3],
    pub temperature: f32,
    pub use_temperature: bool,
    pub cast_shadows: bool,
    pub visible: bool,
    pub affects_world: bool,
    pub atmosphere_sun_light: bool,
    pub atmosphere_sun_light_index: i32,
    pub source_angle: f32,
}

impl UDirectionalLightComponent {
    /// Resolve the light root of the external actor identified by its partition GUID.
    pub fn read(
        bytes: &[u8],
        guid: [u32; 4],
        owner: usize,
        rotation: FQuat,
    ) -> Result<Self, String> {
        let fields = crate::AActor::root_fields(
            bytes,
            guid,
            "DirectionalLight",
            "DirectionalLightComponent",
        )
        .map_err(|e| format!("Light root failed: {e}"))?;
        Self::from_fields(&fields, owner, rotation)
            .map_err(|e| format!("Invalid directional light: {e}"))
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
            temperature: 6500.,
            use_temperature: false,
            color: [1.; 3],
            cast_shadows: true,
            visible: true,
            affects_world: true,
            atmosphere_sun_light: true,
            atmosphere_sun_light_index: 0,
            source_angle: 0.5357,
        };
        for field in fields {
            let name = field.name.as_str();
            let kind = field.types.first().map(String::as_str);
            match name {
                "Intensity" | "Temperature" | "LightSourceAngle" | "IndirectLightingIntensity" => {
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
                    } else if name == "IndirectLightingIntensity" {
                        light.indirect_lighting_intensity = value;
                    } else if name == "LightSourceAngle" {
                        light.source_angle = value;
                    } else {
                        light.temperature = value;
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
