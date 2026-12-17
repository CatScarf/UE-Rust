use super::{FMaterialArgument, FMaterialCompiler, Pin, Scope};
use crate::materials::{FMaterialParameterValue, UMaterialInstance};
use core_uobject::{package::FPackage, property::FPropertyTag as Tag};
use ue_core::archive::FArchive;

#[derive(Clone)]
pub(super) struct FTextureObject {
    pub path: String,
    pub normal: bool,
}

impl FMaterialCompiler<'_> {
    /// Resolve a texture expression without emitting a sample or allocating a numeric register.
    pub(super) fn texture_binding(
        &self,
        package: &FPackage,
        fields: &[Tag<'_>],
        parameter: bool,
    ) -> Result<FTextureObject, String> {
        let mut path =
            Self::import(package, fields, "Texture").map_err(|e| format!("Texture import: {e}"))?;
        if parameter && let Some(field) = fields.iter().find(|f| f.name == "ParameterName") {
            let name = package
                .names
                .resolve(&mut FArchive::new(field.data))
                .map_err(|e| format!("Texture parameter: {e}"))?;
            if name != "None"
                && let Some(value) = UMaterialInstance::texture_override(self.instances, &name)
            {
                match value {
                    FMaterialParameterValue::Texture(Some(import)) => path = import,
                    FMaterialParameterValue::TextureExport { index, object } => {
                        return Err(format!(
                            "Texture {name} requires level resource {object} ({index})"
                        ));
                    }
                    _ => return Err(format!("Invalid texture binding for {name}")),
                }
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
            path: path.to_owned(),
            normal,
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
