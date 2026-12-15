use super::{FMaterialCompiler, FMaterialProgram, Pin, Scope, Tag, Value};
use core_uobject::package::FPackage;
use ue_core::archive::FArchive;

#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub enum EBlendMode {
    #[default]
    Opaque,
    Masked {
        clip: f32,
    },
    Additive,
    Translucent,
}

impl EBlendMode {
    /// Read the blend equation from the material asset rather than the editor graph object.
    pub fn read(bytes: &[u8], package: &FPackage) -> Result<Self, String> {
        let asset = package
            .exports
            .iter()
            .find(|e| e.asset)
            .ok_or("Missing blend mode owner")?;
        let tags =
            Tag::read(bytes, package, asset).map_err(|e| format!("Read material settings: {e}"))?;
        let Some(field) = tags.iter().find(|tag| tag.name == "BlendMode") else {
            return Ok(Self::Opaque);
        };
        let value = package
            .names
            .resolve(&mut FArchive::new(field.data))
            .map_err(|e| format!("Blend mode name: {e}"))?;
        match value.rsplit("::").next() {
            Some("BLEND_Opaque") => Ok(Self::Opaque),
            Some("BLEND_Translucent") => Ok(Self::Translucent),
            Some("BLEND_Additive") => Ok(Self::Additive),
            Some("BLEND_Masked") => {
                let clip = if let Some(tag) = tags.iter().find(|t| t.name == "OpacityMaskClipValue")
                {
                    Value::components::<1>(tag.data)
                        .map_err(|e| format!("Opacity threshold: {e}"))?[0]
                } else {
                    0.3333
                };
                if !clip.is_finite() {
                    return Err("Nonfinite opacity threshold".into());
                }
                Ok(Self::Masked { clip })
            }
            _ => Err(format!("Unsupported mesh blend mode {value}")),
        }
    }
}

impl FMaterialProgram {
    /// Keep neutral opaque programs compact when no optional scalar output is live.
    pub(super) fn has_auxiliary_inputs(&self) -> bool {
        self.blend != EBlendMode::Opaque || self.ambient_occlusion.is_some()
    }

    /// Count the header, expression rows and optional coverage record.
    pub fn scene_rows(&self) -> usize {
        1 + self.instructions.len() + usize::from(self.has_auxiliary_inputs())
    }
}

impl FMaterialCompiler<'_> {
    /// Resolve the shading model on the material owner independently of editor-only graph data.
    pub(super) fn uses_subsurface(scope: &Scope<'_>) -> Result<bool, String> {
        let asset = scope
            .package
            .exports
            .iter()
            .find(|e| e.asset)
            .ok_or("Missing material owner")?;
        let tags = Tag::read(scope.bytes, scope.package, asset)
            .map_err(|e| format!("Material settings: {e}"))?;
        let Some(tag) = tags
            .iter()
            .rev()
            .find(|t| matches!(t.name.as_str(), "ShadingModel" | "LightingModel"))
        else {
            return Ok(false);
        };
        let name = scope
            .package
            .names
            .resolve(&mut FArchive::new(tag.data))
            .map_err(|e| format!("Shading model name: {e}"))?;
        Ok(matches!(
            name.rsplit("::").next(),
            Some("MSM_Subsurface" | "MLM_Subsurface")
        ))
    }

    /// Connect only the optical properties consumed by the selected blend policy.
    pub(super) fn optical_input(
        &mut self,
        scope: &Scope<'_>,
        field: &Tag<'_>,
    ) -> Result<bool, String> {
        let key = field.name.as_str();
        match (self.program.blend, key) {
            (EBlendMode::Opaque, "Opacity") if self.program.subsurface_output.is_some() => {}
            (_, "AmbientOcclusion")
            | (EBlendMode::Masked { .. }, "OpacityMask")
            | (EBlendMode::Additive | EBlendMode::Translucent, "Opacity" | "Refraction") => {}
            (_, "OpacityMask" | "Opacity" | "Refraction") => return Ok(true),
            _ => return Ok(false),
        }
        let pin = Pin::from_package(scope.package, field.data, Some(false))
            .map_err(|e| format!("{key} link: {e}"))?;
        if pin.expression == 0 && pin.constant.is_none() {
            return Ok(true);
        }
        let index = match pin.constant {
            Some(Value::Scalar(v)) => self.push(0, [v; 3]),
            _ => self.emit(scope, pin, 0),
        }
        .map_err(|e| format!("{key} expression: {e}"))?;
        if key == "AmbientOcclusion" {
            if self.program.instructions[index] != [0., 1., 1., 1.] {
                self.program.ambient_occlusion = Some(index);
            }
        } else if key == "Refraction" {
            self.program.refraction_output = Some(index);
        } else {
            self.program.opacity_output = Some(index);
        }
        Ok(true)
    }
}
