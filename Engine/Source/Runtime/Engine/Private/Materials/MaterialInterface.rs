use super::{FMaterialCompiler, FMaterialProgram, Pin};
use super::{Scope, Tag, Value};
use core_uobject::package::FPackage;
use ue_core::archive::FArchive;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EMaterialDomain {
    #[default]
    Surface,
    DeferredDecal,
    LightFunction,
    Volume,
    PostProcess,
    Ui,
}

impl EMaterialDomain {
    /// Decode serialized MaterialDomain names and compact byte ordinals.
    pub(super) fn from_tag(package: &FPackage, tag: Option<&Tag<'_>>) -> Result<Self, String> {
        let Some(tag) = tag else {
            return Ok(Self::Surface);
        };
        if let [byte] = tag.data {
            return Ok(match byte {
                1 => Self::DeferredDecal,
                2 => Self::LightFunction,
                3 => Self::Volume,
                4 => Self::PostProcess,
                5 => Self::Ui,
                _ => Self::Surface,
            });
        }
        let name = package
            .names
            .resolve(&mut FArchive::new(tag.data))
            .map_err(|e| format!("Resolve MaterialDomain: {e}"))?;
        Ok(match name.rsplit("::").next() {
            Some("MD_DeferredDecal") => Self::DeferredDecal,
            Some("MD_LightFunction") => Self::LightFunction,
            Some("MD_Volume") => Self::Volume,
            Some("MD_PostProcess") => Self::PostProcess,
            Some("MD_UI") => Self::Ui,
            _ => Self::Surface,
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EDecalBlendMode {
    #[default]
    Translucent,
    Stain,
    Normal,
    Emissive,
    DBufferColorNormalRoughness,
    DBufferColor,
    DBufferColorNormal,
    DBufferColorRoughness,
    DBufferNormal,
    DBufferNormalRoughness,
    DBufferRoughness,
    VolumetricDistanceFunction,
    AlphaComposite,
    AmbientOcclusion,
}

impl EDecalBlendMode {
    /// Decode serialized DecalBlendMode names and byte ordinals for deferred decals.
    pub(super) fn from_tag(package: &FPackage, tag: Option<&Tag<'_>>) -> Result<Self, String> {
        let Some(tag) = tag else {
            return Ok(Self::Translucent);
        };
        if let [byte] = tag.data {
            return Ok(match byte {
                1 => Self::Stain,
                2 => Self::Normal,
                3 => Self::Emissive,
                4 => Self::DBufferColorNormalRoughness,
                5 => Self::DBufferColor,
                6 => Self::DBufferColorNormal,
                7 => Self::DBufferColorRoughness,
                8 => Self::DBufferNormal,
                9 => Self::DBufferNormalRoughness,
                10 => Self::DBufferRoughness,
                11 => Self::VolumetricDistanceFunction,
                12 => Self::AlphaComposite,
                13 => Self::AmbientOcclusion,
                _ => Self::Translucent,
            });
        }
        let name = package
            .names
            .resolve(&mut FArchive::new(tag.data))
            .map_err(|e| format!("Resolve DecalBlendMode: {e}"))?;
        Ok(match name.rsplit("::").next() {
            Some("DBM_Stain") => Self::Stain,
            Some("DBM_Normal") => Self::Normal,
            Some("DBM_Emissive") => Self::Emissive,
            Some("DBM_DBuffer_ColorNormalRoughness") => Self::DBufferColorNormalRoughness,
            Some("DBM_DBuffer_Color") => Self::DBufferColor,
            Some("DBM_DBuffer_ColorNormal") => Self::DBufferColorNormal,
            Some("DBM_DBuffer_ColorRoughness") => Self::DBufferColorRoughness,
            Some("DBM_DBuffer_Normal") => Self::DBufferNormal,
            Some("DBM_DBuffer_NormalRoughness") => Self::DBufferNormalRoughness,
            Some("DBM_DBuffer_Roughness") => Self::DBufferRoughness,
            Some("DBM_Volumetric_DistanceFunction") => Self::VolumetricDistanceFunction,
            Some("DBM_AlphaComposite") => Self::AlphaComposite,
            Some("DBM_AmbientOcclusion") => Self::AmbientOcclusion,
            _ => Self::Translucent,
        })
    }
}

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
    Unlit,
    #[default]
    DefaultLit,
    Subsurface,
    PreintegratedSkin,
    SubsurfaceProfile,
    TwoSidedFoliage,
    Hair,
    Cloth,
}

impl EMaterialShadingModel {
    /// Resolve the legacy property spelling as well as the current shading model name.
    pub(super) fn from_name(name: Option<&str>) -> Self {
        match name {
            Some("MSM_Unlit" | "MLM_Unlit") => Self::Unlit,
            Some("MSM_Subsurface" | "MLM_Subsurface") => Self::Subsurface,
            Some("MSM_PreintegratedSkin" | "MLM_PreintegratedSkin") => Self::PreintegratedSkin,
            Some("MSM_SubsurfaceProfile") => Self::SubsurfaceProfile,
            Some("MSM_TwoSidedFoliage") => Self::TwoSidedFoliage,
            Some("MSM_Hair") => Self::Hair,
            Some("MSM_Cloth") => Self::Cloth,
            _ => Self::DefaultLit,
        }
    }

    /// Map the material model to the deferred shading ID used by the packed GBuffer.
    pub(super) fn gbuffer_id(self) -> u8 {
        match self {
            Self::Unlit => 0,
            Self::DefaultLit => 1,
            Self::Subsurface => 2,
            Self::PreintegratedSkin => 3,
            Self::SubsurfaceProfile => 5,
            Self::TwoSidedFoliage => 6,
            Self::Hair => 7,
            Self::Cloth => 8,
        }
    }

    /// Determine which models store a color in the custom data attachment.
    pub(super) fn has_subsurface_color(self) -> bool {
        matches!(
            self,
            Self::Subsurface
                | Self::PreintegratedSkin
                | Self::SubsurfaceProfile
                | Self::TwoSidedFoliage
                | Self::Cloth
        )
    }

    /// Resolve the Lumen capture permutation independently of the GBuffer channel.
    pub(super) fn shader_id(self) -> &'static str {
        match self {
            Self::Unlit => "SHADINGMODELID_UNLIT",
            Self::DefaultLit => "SHADINGMODELID_DEFAULT_LIT",
            Self::Subsurface => "SHADINGMODELID_SUBSURFACE",
            Self::PreintegratedSkin => "SHADINGMODELID_PREINTEGRATED_SKIN",
            Self::SubsurfaceProfile => "SHADINGMODELID_SUBSURFACE_PROFILE",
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
    /// Report the [Emissive, GBufferA, GBufferB, GBufferC] targets written by a decal blend mode.
    pub fn decal_outputs(&self) -> [bool; 4] {
        if self.decal_blend_mode == EDecalBlendMode::VolumetricDistanceFunction {
            return [false; 4];
        }
        let emissive =
            self.emissive_output.is_some() || self.decal_blend_mode == EDecalBlendMode::Emissive;
        let normal = !matches!(
            self.decal_blend_mode,
            EDecalBlendMode::Stain
                | EDecalBlendMode::Emissive
                | EDecalBlendMode::AlphaComposite
                | EDecalBlendMode::DBufferColor
                | EDecalBlendMode::DBufferRoughness
                | EDecalBlendMode::DBufferColorRoughness
                | EDecalBlendMode::AmbientOcclusion
        );
        let roughness = !matches!(
            self.decal_blend_mode,
            EDecalBlendMode::Stain
                | EDecalBlendMode::Emissive
                | EDecalBlendMode::Normal
                | EDecalBlendMode::DBufferColor
                | EDecalBlendMode::DBufferNormal
                | EDecalBlendMode::DBufferColorNormal
                | EDecalBlendMode::AmbientOcclusion
        );
        let base_color = !matches!(
            self.decal_blend_mode,
            EDecalBlendMode::Normal
                | EDecalBlendMode::DBufferNormal
                | EDecalBlendMode::DBufferRoughness
                | EDecalBlendMode::DBufferNormalRoughness
                | EDecalBlendMode::Emissive
                | EDecalBlendMode::AmbientOcclusion
        );
        [emissive, normal, roughness, base_color]
    }

    /// Normalize deferred decal blend state and disconnect channels excluded by DecalBlendMode.
    pub(super) fn apply_decal_fixups(&mut self, default_color: super::Register) {
        if self.domain != EMaterialDomain::DeferredDecal {
            return;
        }
        self.blend = if self.decal_blend_mode == EDecalBlendMode::Stain {
            EBlendMode::Modulate
        } else {
            EBlendMode::Translucent
        };
        let [_, normal, roughness, base_color] = self.decal_outputs();
        if !base_color {
            self.color = default_color;
        }
        if !normal {
            self.normal_output = None;
        }
        if !roughness {
            self.metallic_output = None;
            self.specular_output = None;
            self.roughness_output = None;
        }
    }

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
    /// Resolve shading model, material domain, and decal blend mode on the material owner.
    pub(super) fn material_settings(
        scope: &Scope<'_>,
    ) -> Result<(Option<String>, EMaterialDomain, EDecalBlendMode, bool), String> {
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
        let domain = EMaterialDomain::from_tag(
            scope.package,
            tags.iter().rev().find(|t| t.name == "MaterialDomain"),
        )
        .map_err(|e| format!("Resolve material domain: {e}"))?;
        let decal_blend = EDecalBlendMode::from_tag(
            scope.package,
            tags.iter().rev().find(|t| t.name == "DecalBlendMode"),
        )
        .map_err(|e| format!("Resolve decal blend mode: {e}"))?;
        let two_sided = tags
            .iter()
            .any(|tag| tag.name == "TwoSided" && tag.flags & 16 != 0);
        Ok((model, domain, decal_blend, two_sided))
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
            (_, "Opacity") if self.program.domain == EMaterialDomain::DeferredDecal => {}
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
