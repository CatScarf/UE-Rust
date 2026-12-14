use super::{UControlRig, V};
use core_uobject::{package::FPackage, property::FPropertyTag as Tag};
use ue_core::archive::FArchive;

pub struct FAnimNodeControlRig {
    pub package: String,
    pub inputs: Vec<(String, String)>,
}

impl FAnimNodeControlRig {
    /// Resolve generated property names in the order used by the parent animation class.
    fn names(fields: &[Tag<'_>], key: &str, pkg: &FPackage) -> Result<Vec<String>, String> {
        let data = fields
            .iter()
            .find(|t| t.name == key)
            .ok_or_else(|| format!("Missing {key}"))?;
        let mut ar = FArchive::new(data.data);
        let count = ar.count(key).map_err(|e| format!("Names {key}: {e}"))?;
        (0..count)
            .map(|i| {
                pkg.names
                    .resolve(&mut ar)
                    .map_err(|e| format!("{key}[{i}]: {e}"))
            })
            .collect()
    }

    /// Resolve a live control rig node and pair source and target instance properties.
    pub fn read(fields: &[Tag<'_>], pkg: &FPackage) -> Result<Option<Self>, String> {
        let Some(class) = fields.iter().find(|t| t.name == "ControlRigClass") else {
            return Ok(None);
        };
        if fields
            .iter()
            .any(|t| t.name == "bExecute" && t.flags & 16 == 0)
        {
            return Ok(None);
        }
        let id = class
            .object_index()
            .map_err(|e| format!("Rig class: {e}"))?;
        if id == 0 {
            return Ok(None);
        }
        let package = pkg
            .imported_package(id)
            .map_err(|e| format!("Rig class import: {e}"))?
            .ok_or("Missing control rig package")?
            .to_owned();
        let from = Self::names(fields, "SourcePropertyNames", pkg)
            .map_err(|e| format!("Input fields: {e}"))?;
        let to = Self::names(fields, "DestPropertyNames", pkg)
            .map_err(|e| format!("Output fields: {e}"))?;
        if from.len() != to.len() {
            return Err("Mismatched rig property mapping".into());
        }
        Ok(Some(Self {
            package,
            inputs: from.into_iter().zip(to).collect(),
        }))
    }
}

impl UControlRig {
    /// Bind Blueprint-declared defaults in reflection order to external VM slots.
    fn variables(bytes: &[u8], pkg: &FPackage) -> Result<Vec<(String, V)>, String> {
        let asset = pkg
            .exports
            .iter()
            .find(|e| e.asset && pkg.object(e.class) == Ok("ControlRigBlueprint"))
            .ok_or("No control rig blueprint")?;
        let fields = Tag::read(bytes, pkg, asset).map_err(|e| format!("Rig Blueprint: {e}"))?;
        let Some(vars) = fields.iter().find(|t| t.name == "NewVariables") else {
            return Ok(Vec::new());
        };
        let rows = vars
            .structures(&pkg.names, pkg.summary.ue5, "BPVariableDescription")
            .map_err(|e| format!("Rig variables: {e}"))?;
        let mut external = Vec::new();
        for row in rows {
            let field = |key: &str| {
                row.iter()
                    .find(|t| t.name == key)
                    .map(|t| FArchive::new(t.data))
                    .ok_or_else(|| format!("Missing variable {key}"))
            };
            let name = pkg
                .names
                .resolve(&mut field("VarName")?)
                .map_err(|e| format!("Rig property: {e}"))?;
            let mut pin = field("VarType")?;
            let category = pkg
                .names
                .resolve(&mut pin)
                .map_err(|e| format!("Pin {name}: {e}"))?;
            let sub = pkg
                .names
                .resolve(&mut pin)
                .map_err(|e| format!("Pin subtype {name}: {e}"))?;
            let text = field("DefaultValue")?
                .string()
                .map_err(|e| format!("Default {name}: {e}"))?;
            let value = match (category.as_str(), sub.as_str()) {
                ("bool", _) => V::Bool(
                    text.to_ascii_lowercase()
                        .parse()
                        .map_err(|e| format!("Bool {name}: {e}"))?,
                ),
                ("real", "double") => {
                    V::Double(text.parse().map_err(|e| format!("Double {name}: {e}"))?)
                }
                ("real", "float") => {
                    V::Float(text.parse().map_err(|e| format!("Float {name}: {e}"))?)
                }
                _ => return Err(format!("Unsupported rig input {name}: {category}/{sub}")),
            };
            external.push((name, value))
        }
        Ok(external)
    }

    /// Allocate an independent rig per character and link the active skeleton by bone name.
    pub fn bind<'a>(
        bytes: &[u8],
        pkg: &FPackage,
        bones: impl Iterator<Item = (&'a str, Option<usize>)>,
    ) -> Result<Self, String> {
        let vm = rig_vm::URigVM::load(bytes, pkg).map_err(|e| format!("Rig bytecode: {e}"))?;
        let properties = Self::variables(bytes, pkg).map_err(|e| format!("Host variables: {e}"))?;
        let variables = properties
            .iter()
            .enumerate()
            .map(|(i, (name, _))| (name.clone(), i))
            .collect();
        let memory =
            rig_vm::FRigVMMemory::new(&vm, pkg, properties.into_iter().map(|(_, v)| v).collect())
                .map_err(|e| format!("Rig registers: {e}"))?;
        let mut indices = std::collections::BTreeMap::new();
        let mut parents = Vec::new();
        for (i, (name, parent)) in bones.enumerate() {
            if parent.is_some_and(|p| p >= i)
                || indices.insert(name.to_ascii_lowercase(), i).is_some()
            {
                return Err(format!("Invalid rig hierarchy at {name}"));
            }
            parents.push(parent)
        }
        Ok(Self {
            code: vm.code,
            functions: vm.functions,
            memory,
            variables,
            parents,
            indices,
            smoothing: Default::default(),
            diagnostics: Default::default(),
        })
    }
}
