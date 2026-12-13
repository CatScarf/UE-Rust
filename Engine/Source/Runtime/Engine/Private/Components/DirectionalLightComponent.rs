use core_uobject::{package::FPackage, property::FPropertyTag};
use ue_core::color::FLinearColor;
use ue_core::{archive::FArchive, transform::FQuat};

#[derive(Clone, Debug, core_uobject_macros::UClass)]
pub struct UDirectionalLightComponent {
    pub owner: usize,
    pub direction: [f32; 3],
    pub intensity: f32,
    pub color: [f32; 3],
    pub temperature: f32,
    pub use_temperature: bool,
    pub cast_shadows: bool,
    pub visible: bool,
    pub affects_world: bool,
}

impl UDirectionalLightComponent {
    /// Resolve the light root of the external actor identified by its partition GUID.
    pub fn read(
        bytes: &[u8],
        guid: [u32; 4],
        owner: usize,
        rotation: FQuat,
    ) -> Result<Self, String> {
        let package = FPackage::read(bytes).map_err(|e| format!("Light package failed: {e}"))?;
        for export in &package.exports {
            if package
                .object(export.class)
                .map_err(|e| format!("Light actor class failed: {e}"))?
                != "DirectionalLight"
            {
                continue;
            }
            let tags = FPropertyTag::read(bytes, &package, export)
                .map_err(|e| format!("Light actor tags failed: {e}"))?;
            let Some(id) = tags.iter().find(|p| p.name == "ActorGuid") else {
                continue;
            };
            if FArchive::new(id.data)
                .guid()
                .map_err(|e| format!("Light GUID failed: {e}"))?
                != guid
            {
                continue;
            }
            let root = tags
                .iter()
                .find(|p| p.name == "RootComponent")
                .ok_or("Missing light root")?
                .object_index()
                .map_err(|e| format!("Light root failed: {e}"))?;
            if root <= 0 {
                return Err(format!("Expected local light root, got {root}"));
            }
            let component = package
                .exports
                .get(root as usize - 1)
                .ok_or("Missing light component")?;
            if package
                .object(component.class)
                .map_err(|e| format!("Light type failed: {e}"))?
                != "DirectionalLightComponent"
            {
                return Err("Unexpected light root class".into());
            }
            let fields = FPropertyTag::read(bytes, &package, component)
                .map_err(|e| format!("Directional light tags failed: {e}"))?;
            return Self::from_fields(&fields, owner, rotation)
                .map_err(|e| format!("Invalid directional light: {e}"));
        }
        Err(format!("Missing directional light {guid:x?}"))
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
            temperature: 6500.,
            use_temperature: false,
            color: [1.; 3],
            cast_shadows: true,
            visible: true,
            affects_world: true,
        };
        for field in fields {
            let name = field.name.as_str();
            let kind = field.types.first().map(String::as_str);
            match name {
                "Intensity" | "Temperature" => {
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
                "bUseTemperature" | "CastShadows" | "bVisible" | "bAffectsWorld" => {
                    if kind != Some("BoolProperty") || !field.data.is_empty() {
                        return Err(format!("Malformed flag {name}"));
                    }
                    let value = field.flags & 16 != 0;
                    match name {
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
