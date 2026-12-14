use crate::{
    delegates::name,
    modifiers::{UInputModifier, variant},
};
use core_uobject::{package::FPackage, property::FPropertyTag};
use std::path::{Component, Path};
use ue_core::archive::FArchive;

#[derive(Debug)]
pub struct UInputAction {
    pub name: String,
    pub package: String,
    pub dimensions: usize,
    pub cumulative: bool,
    pub consume_input: bool,
    pub modifiers: Vec<UInputModifier>,
    pub triggers: Vec<crate::UInputTrigger>,
}

#[derive(Debug)]
pub struct FEnhancedActionKeyMapping {
    pub key: String,
    pub action: usize,
    pub modifiers: Vec<UInputModifier>,
    pub triggers: Vec<crate::UInputTrigger>,
}

#[derive(Debug, Default)]
pub struct UInputMappingContext {
    pub actions: Vec<UInputAction>,
    pub mappings: Vec<FEnhancedActionKeyMapping>,
}

/// Read a top-level asset of the requested class without interpreting editor exports.
fn properties<'a>(
    bytes: &'a [u8],
    package: &FPackage,
    class: &str,
    asset: &str,
) -> Result<Vec<FPropertyTag<'a>>, String> {
    for export in &package.exports {
        if export.outer == 0
            && export.name.eq_ignore_ascii_case(asset)
            && package
                .object(export.class)
                .map_err(|e| format!("Class of {asset}: {e}"))?
                == class
        {
            return FPropertyTag::read(bytes, package, export)
                .map_err(|e| format!("Read {asset}: {e}"));
        }
    }
    Err(format!("Missing {class} {asset}"))
}

impl UInputAction {
    /// Resolve an imported action relative to the project's content mount.
    fn load(content: &Path, path: &str, asset: &str) -> Result<Self, String> {
        let relative = path
            .strip_prefix("/Game/")
            .ok_or_else(|| format!("Unknown input mount {path}"))?;
        if relative.contains(['\\', ':', '.'])
            || !Path::new(relative)
                .components()
                .all(|c| matches!(c, Component::Normal(_)))
        {
            return Err(format!("Invalid input package {path}"));
        }
        let bytes = std::fs::read(content.join(relative).with_extension("uasset"))
            .map_err(|e| format!("Read {path}: {e}"))?;
        let package = FPackage::read(&bytes).map_err(|e| format!("Action tables {path}: {e}"))?;
        let tags = properties(&bytes, &package, "InputAction", asset)
            .map_err(|e| format!("Action {path}: {e}"))?;
        let mut dimensions = 0;
        let mut cumulative = false;
        for t in &tags {
            match t.name.as_str() {
                "ValueType" => {
                    dimensions = match variant(&package, t)
                        .map_err(|e| format!("Action type: {e}"))?
                        .as_str()
                    {
                        "Boolean" => 0,
                        "Axis1D" => 1,
                        "Axis2D" => 2,
                        "Axis3D" => 3,
                        s => return Err(format!("Unknown value type {s}")),
                    }
                }
                "AccumulationBehavior" => {
                    cumulative = match variant(&package, t)
                        .map_err(|e| format!("Accumulation: {e}"))?
                        .as_str()
                    {
                        "Cumulative" => true,
                        "TakeHighestAbsoluteValue" => false,
                        s => return Err(format!("Unknown accumulation {s}")),
                    }
                }
                _ => {}
            }
        }
        Ok(Self {
            name: asset.to_owned(),
            package: path.to_owned(),
            dimensions,
            cumulative,
            consume_input: tags
                .iter()
                .find(|t| t.name == "bConsumeInput")
                .is_none_or(|t| t.flags & 0x10 != 0),
            triggers: crate::UInputTrigger::load(&bytes, &package, &tags)
                .map_err(|e| format!("Action {asset}: {e}"))?,
            modifiers: UInputModifier::chain(&bytes, &package, &tags)
                .map_err(|e| format!("Action {asset}: {e}"))?,
        })
    }
}

impl UInputMappingContext {
    /// Link both legacy Mappings and the current DefaultKeyMappings container.
    pub fn load(path: &Path) -> Result<Self, String> {
        let content = path
            .ancestors()
            .find(|p| {
                p.file_name()
                    .is_some_and(|f| f.eq_ignore_ascii_case("Content"))
            })
            .ok_or_else(|| format!("No Content mount for {}", path.display()))?;
        let asset = path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(|| format!("Invalid context path {}", path.display()))?;
        let bytes = std::fs::read(path).map_err(|e| format!("Read {asset}: {e}"))?;
        let package = FPackage::read(&bytes).map_err(|e| format!("Context tables: {e}"))?;
        let mut fields = properties(&bytes, &package, "InputMappingContext", asset)
            .map_err(|e| format!("Context {asset}: {e}"))?;
        let nested = |data| {
            FPropertyTag::fields(
                &mut FArchive::new(data),
                &package.names,
                package.summary.ue5,
            )
        };
        if let Some(tag) = fields.iter().find(|t| t.name == "DefaultKeyMappings") {
            fields = nested(tag.data).map_err(|e| format!("Default mappings: {e}"))?;
        }
        let mut context = Self::default();
        let Some(tag) = fields.iter().find(|t| t.name == "Mappings") else {
            return Ok(context);
        };
        let rows = tag
            .structures(
                &package.names,
                package.summary.ue5,
                "EnhancedActionKeyMapping",
            )
            .map_err(|e| format!("Mappings: {e}"))?;
        for (i, row) in rows.iter().enumerate() {
            let Some(action) = row.iter().find(|t| t.name == "Action") else {
                continue;
            };
            let index = action
                .object_index()
                .map_err(|e| format!("Mapping {i} action {:?}: {e}", action.types))?;
            let Some(path) = package
                .imported_package(index)
                .map_err(|e| format!("Mapping {i} package: {e}"))?
            else {
                continue;
            };
            let asset = package
                .object(index)
                .map_err(|e| format!("Action {i}: {e}"))?;
            let Some(key) = row.iter().find(|t| t.name == "Key") else {
                continue;
            };
            let parts = nested(key.data).map_err(|e| format!("Mapping {i} key: {e}"))?;
            let Some(tag) = parts.iter().find(|t| t.name == "KeyName") else {
                continue;
            };
            let key = name(&package, tag).map_err(|e| format!("Key {i}: {e}"))?;
            let action = if let Some(n) = context
                .actions
                .iter()
                .position(|a| a.package == path && a.name == asset)
            {
                n
            } else {
                context.actions.push(
                    UInputAction::load(content, path, asset)
                        .map_err(|e| format!("Mapping {key}: {e}"))?,
                );
                context.actions.len() - 1
            };
            let modifiers = UInputModifier::chain(&bytes, &package, row)
                .map_err(|e| format!("Key {key}: {e}"))?;
            let triggers = crate::UInputTrigger::load(&bytes, &package, row)
                .map_err(|e| format!("Key {key}: {e}"))?;
            context.mappings.push(FEnhancedActionKeyMapping {
                key,
                action,
                modifiers,
                triggers,
            });
        }
        Ok(context)
    }
}
