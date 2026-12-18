use super::{FMaterialArgument, FMaterialCompiler, Pin, Scope};
use crate::materials::{FMaterialParameterValue, UMaterialInstance};
use core_uobject::{package::FPackage, property::FPropertyTag as Tag};
use ue_core::archive::FArchive;

#[derive(Clone)]
pub(super) struct FTextureObject {
    pub path: String,
    pub normal: bool,
    pub param_name: Option<String>,
}

impl FMaterialCompiler<'_> {
    /// Resolve a texture expression without emitting a sample or allocating a numeric register.
    pub(super) fn texture_binding(
        &self,
        package: &FPackage,
        fields: &[Tag<'_>],
        parameter: bool,
    ) -> Result<FTextureObject, String> {
        self.texture_binding_with_defaults(package, fields, parameter, None, None)
    }

    /// Resolve a Paper2D SpriteTextureSampler expression with native placeholder defaults.
    pub(super) fn sprite_sampler_binding(
        &self,
        package: &FPackage,
        fields: &[Tag<'_>],
    ) -> Result<FTextureObject, String> {
        let additional = fields
            .iter()
            .find(|t| t.name == "bSampleAdditionalTextures")
            .is_some_and(|t| t.flags & 16 != 0);
        let default_param = if additional {
            let slot = fields
                .iter()
                .find(|t| t.name == "AdditionalSlotIndex")
                .map(|t| FArchive::new(t.data).i32("AdditionalSlotIndex"))
                .transpose()
                .map_err(|e| format!("Sprite additional slot: {e}"))?
                .unwrap_or(0);
            format!("SpriteAdditionalTexture_{slot}")
        } else {
            "SpriteTexture".to_owned()
        };
        self.texture_binding_with_defaults(
            package,
            fields,
            true,
            Some(paper2d::DUMMY_SPRITE_TEXTURE),
            Some(&default_param),
        )
    }

    /// Resolve a texture expression with optional CDO fallback texture and parameter name.
    fn texture_binding_with_defaults<'a>(
        &'a self,
        package: &'a FPackage,
        fields: &[Tag<'_>],
        parameter: bool,
        default_texture: Option<&'a str>,
        default_param: Option<&str>,
    ) -> Result<FTextureObject, String> {
        let explicit_name = fields
            .iter()
            .find(|f| f.name == "ParameterName")
            .map(|field| package.names.resolve(&mut FArchive::new(field.data)))
            .transpose()
            .map_err(|e| format!("Texture parameter: {e}"))?;
        let param_name = explicit_name
            .as_deref()
            .filter(|name| *name != "None")
            .or(default_param);
        let mut path = match fields.iter().find(|f| f.name == "Texture") {
            Some(_) => Self::import(package, fields, "Texture")
                .map_err(|e| format!("Texture import: {e}"))?
                .to_owned(),
            None => match (default_texture, parameter, param_name) {
                (Some(fallback), _, _) => fallback.to_owned(),
                (None, true, Some(name)) => format!("__DynamicTexture:{name}"),
                _ => return Err("Texture import: Missing Texture".into()),
            },
        };
        if parameter
            && let Some(name) = param_name
            && let Some(value) = UMaterialInstance::texture_override(self.instances, name)
        {
            match value {
                FMaterialParameterValue::Texture(Some(import)) => path = (*import).to_owned(),
                FMaterialParameterValue::TextureExport { index, object } => {
                    return Err(format!(
                        "Texture {name} requires level resource {object} ({index})"
                    ));
                }
                _ => return Err(format!("Invalid texture binding for {name}")),
            }
        }
        let normal = if let Some(tag) = fields.iter().find(|t| t.name == "SamplerType") {
            let kind = package
                .names
                .resolve(&mut FArchive::new(tag.data))
                .map_err(|e| format!("Texture sampler type: {e}"))?;
            matches!(
                kind.as_str(),
                "SAMPLERTYPE_Normal" | "SAMPLERTYPE_VirtualNormal"
            )
        } else {
            false
        };
        Ok(FTextureObject {
            path,
            normal,
            param_name: param_name.filter(|_| parameter).map(str::to_owned),
        })
    }

    /// Preserve texture objects across function inputs, including nested calls and preview defaults.
    pub(super) fn texture_object(
        &self,
        scope: &Scope<'_>,
        pin: &Pin,
        depth: usize,
    ) -> Result<Option<FTextureObject>, String> {
        if depth >= 96 {
            return Err("Texture binding recursion limit".into());
        }
        let pin = pin
            .routed(scope.bytes, scope.package, self.instances)
            .map_err(|e| format!("Route texture: {e}"))?;
        if pin.expression <= 0 || pin.output != 0 {
            return Ok(None);
        }
        let export = scope
            .package
            .exports
            .get(pin.expression as usize - 1)
            .ok_or("Missing texture expression")?;
        let kind = scope
            .package
            .object(export.class)
            .map_err(|e| format!("Texture class: {e}"))?;
        if !matches!(
            kind,
            "MaterialExpressionTextureObject"
                | "MaterialExpressionTextureObjectParameter"
                | "MaterialExpressionFunctionInput"
        ) {
            return Ok(None);
        }
        let tags = Tag::read(scope.bytes, scope.package, export)
            .map_err(|e| format!("Read {}: {e}", export.name))?;
        if kind != "MaterialExpressionFunctionInput" {
            return self
                .texture_binding(scope.package, &tags, kind.ends_with("Parameter"))
                .map(Some)
                .map_err(|e| format!("Bind {}: {e}", export.name));
        }
        let id = Self::guid(&tags, "Id").map_err(|e| format!("Function argument ID: {e}"))?;
        if let Some(arg) = scope.args.get(&id) {
            return match arg {
                FMaterialArgument::Pending(caller_pin) => {
                    let caller = scope.caller.ok_or("Missing function caller scope")?;
                    self.texture_object(caller, caller_pin, depth + 1)
                }
                FMaterialArgument::Value { .. } => Ok(None),
            };
        }
        if tags
            .iter()
            .any(|t| t.name == "bUsePreviewValueAsDefault" && t.flags & 16 != 0)
            && tags.iter().any(|t| t.name == "Preview")
        {
            let preview = Self::pin(scope.package, &tags, "Preview")
                .map_err(|e| format!("Texture preview: {e}"))?;
            return self
                .texture_object(scope, &preview, depth + 1)
                .map_err(|e| format!("Preview argument {id:x?}: {e}"));
        }
        Ok(None)
    }
}
