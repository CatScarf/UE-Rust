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
    Modulate,
    Translucent,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EMaterialShadingModel {
    #[default]
    DefaultLit,
    Subsurface,
    TwoSidedFoliage,
    Hair,
    Cloth,
}

impl EMaterialShadingModel {
    /// Resolve the legacy property spelling as well as the current shading model name.
    pub(super) fn from_name(name: Option<&str>) -> Self {
        match name {
            Some("MSM_Subsurface" | "MLM_Subsurface") => Self::Subsurface,
            Some("MSM_TwoSidedFoliage") => Self::TwoSidedFoliage,
            Some("MSM_Hair") => Self::Hair,
            Some("MSM_Cloth") => Self::Cloth,
            _ => Self::DefaultLit,
        }
    }

    /// Map the material model to the deferred shading ID used by the packed GBuffer.
    pub(super) fn gbuffer_id(self) -> u8 {
        match self {
            Self::DefaultLit => 1,
            Self::Subsurface => 2,
            Self::TwoSidedFoliage => 6,
            Self::Hair => 7,
            Self::Cloth => 8,
        }
    }

    /// Determine which models store a color in the custom data attachment.
    pub(super) fn has_subsurface_color(self) -> bool {
        matches!(self, Self::Subsurface | Self::TwoSidedFoliage | Self::Cloth)
    }

    /// Resolve the Lumen capture permutation independently of the GBuffer channel.
    pub(super) fn shader_id(self) -> &'static str {
        match self {
            Self::DefaultLit => "SHADINGMODELID_DEFAULT_LIT",
            Self::Subsurface => "SHADINGMODELID_SUBSURFACE",
            Self::TwoSidedFoliage => "SHADINGMODELID_TWOSIDED_FOLIAGE",
            Self::Hair => "SHADINGMODELID_HAIR",
            Self::Cloth => "SHADINGMODELID_CLOTH",
        }
    }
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
            Some("BLEND_Modulate") => Ok(Self::Modulate),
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
    pub(super) fn shading_model(scope: &Scope<'_>) -> Result<(Option<String>, bool), String> {
        let asset = scope
            .package
            .exports
            .iter()
            .find(|e| e.asset)
            .ok_or("Missing material owner")?;
        let tags = Tag::read(scope.bytes, scope.package, asset)
            .map_err(|e| format!("Material settings: {e}"))?;
        let resolve = |keys: &[&str]| -> Result<Option<String>, String> {
            tags.iter()
                .rev()
                .find(|t| keys.contains(&t.name.as_str()))
                .map(|tag| {
                    scope
                        .package
                        .names
                        .resolve(&mut FArchive::new(tag.data))
                        .map_err(|e| format!("Material setting {}: {e}", tag.name))
                })
                .transpose()
        };
        let model = resolve(&["ShadingModel", "LightingModel"])
            .map_err(|e| format!("Resolve shading model: {e}"))?;
        let domain =
            resolve(&["MaterialDomain"]).map_err(|e| format!("Resolve material domain: {e}"))?;
        Ok((
            model,
            domain.as_deref().and_then(|s| s.rsplit("::").next()) == Some("MD_Volume"),
        ))
    }

    /// Bind the shared cloth amount or hair backlighting input in the material graph.
    pub(super) fn bind_custom_data0(
        &mut self,
        scope: &Scope<'_>,
        field: &Tag<'_>,
    ) -> Result<(), String> {
        let pin = Pin::from_package(scope.package, field.data, Some(false))
            .map_err(|e| format!("Read {}: {e}", field.name))?;
        let value = match pin.constant {
            Some(Value::Scalar(value)) => self.push(0, [value; 3]),
            None if pin.expression != 0 => self.emit(scope, pin, 0),
            None => return Ok(()),
            _ => return Err(format!("Non-scalar {} input", field.name)),
        }
        .map_err(|e| format!("Compile {}: {e}", field.name))?;
        self.program.custom_data0 = Some(value);
        Ok(())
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
