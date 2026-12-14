use core_uobject::property::FPropertyTag;
use ue_core::color::FLinearColor;
pub use ue_core::sh_math::FSHVectorRGB3;

#[derive(Clone, Debug, PartialEq, core_uobject_macros::UClass)]
pub struct USkyLightComponent {
    pub owner: usize,
    pub visible: bool,
    pub affects_world: bool,
    pub real_time_capture: bool,
    pub captured_scene: bool,
    pub intensity: f32,
    pub color: [f32; 3],
    pub lower_solid: bool,
    pub lower_color: [f32; 3],
}

impl USkyLightComponent {
    /// Resolve a sky light root in a native external actor package.
    pub fn read(bytes: &[u8], guid: [u32; 4], owner: usize) -> Result<Self, String> {
        let package = core_uobject::package::FPackage::read(bytes)
            .map_err(|e| format!("Sky package: {e}"))?;
        let fields =
            crate::AActor::root_fields_in(&package, bytes, guid, "SkyLight", "SkyLightComponent")
                .map_err(|e| format!("Sky light root failed: {e}"))?;
        Self::from_package(&package, owner, &fields).map_err(|e| format!("Read sky source: {e}"))
    }

    /// Resolve sky capture settings against an existing level name map.
    pub(crate) fn from_package(
        package: &core_uobject::package::FPackage,
        owner: usize,
        fields: &[FPropertyTag<'_>],
    ) -> Result<Self, String> {
        let mut light = Self::from_fields(fields, owner)
            .map_err(|e| format!("Invalid sky light settings: {e}"))?;
        if let Some(source) = fields.iter().find(|f| f.name == "SourceType") {
            let name = package
                .names
                .resolve(&mut ue_core::archive::FArchive::new(source.data))
                .map_err(|e| format!("Sky source type failed: {e}"))?;
            light.captured_scene = match name.rsplit("::").next() {
                Some("SLS_CapturedScene") => true,
                Some("SLS_SpecifiedCubemap") => false,
                _ => return Err(format!("Unsupported sky source {name}")),
            };
        }
        Ok(light)
    }

    /// Decode the capture mode, light tint and lower hemisphere controls.
    pub fn from_fields(fields: &[FPropertyTag<'_>], owner: usize) -> Result<Self, String> {
        let mut light = Self {
            owner,
            visible: true,
            affects_world: true,
            real_time_capture: false,
            captured_scene: true,
            intensity: 1.,
            color: [1.; 3],
            lower_solid: true,
            lower_color: [0.; 3],
        };
        for field in fields {
            let kind = field.types.first().map(String::as_str);
            let name = field.name.as_str();
            match name {
                "bVisible" | "bAffectsWorld" | "bRealTimeCapture" | "bLowerHemisphereIsBlack" => {
                    if kind != Some("BoolProperty") || !field.data.is_empty() {
                        return Err(format!("Invalid sky light flag {name}"));
                    }
                    let value = field.flags & 16 != 0;
                    match name {
                        "bVisible" => light.visible = value,
                        "bAffectsWorld" => light.affects_world = value,
                        "bRealTimeCapture" => light.real_time_capture = value,
                        _ => light.lower_solid = value,
                    }
                }

                "Intensity" => {
                    if kind != Some("FloatProperty") {
                        return Err("Expected sky light intensity float".into());
                    }
                    light.intensity = f32::from_le_bytes(
                        field
                            .data
                            .try_into()
                            .map_err(|e| format!("Invalid sky light intensity: {e}"))?,
                    );
                    if !light.intensity.is_finite() {
                        return Err("Non-finite sky light intensity".into());
                    }
                }
                "LightColor" => {
                    if kind != Some("StructProperty")
                        || field.types.get(1).map(String::as_str) != Some("Color")
                    {
                        return Err("Expected sky light FColor".into());
                    }
                    let [r, g, b, _] = FLinearColor::from_bgra(
                        field
                            .data
                            .try_into()
                            .map_err(|e| format!("Invalid sky light tint: {e}"))?,
                    )
                    .0;
                    light.color = [r, g, b];
                }
                "LowerHemisphereColor" => {
                    if kind != Some("StructProperty")
                        || field.types.get(1).map(String::as_str) != Some("LinearColor")
                    {
                        return Err("Expected lower hemisphere FLinearColor".into());
                    }
                    let [r, g, b, _] =
                        crate::materials::FMaterialParameterValue::components(field.data)
                            .map_err(|e| format!("Invalid lower hemisphere: {e}"))?;
                    light.lower_color = [r, g, b];
                }
                _ => {}
            }
        }
        Ok(light)
    }

    /// Apply the component tint and optional solid lower hemisphere during capture.
    pub fn radiance(&self, z: f32, sky: [f32; 3]) -> [f32; 3] {
        if !self.visible || !self.affects_world || !self.captured_scene {
            return [0.; 3];
        }
        let sample = if z < 0. && self.lower_solid {
            self.lower_color
        } else {
            sky
        };
        std::array::from_fn(|j| sample[j] * self.color[j] * self.intensity.max(0.))
    }
}
