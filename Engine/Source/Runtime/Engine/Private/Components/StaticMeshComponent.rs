use core_uobject::{package::FPackage, property::FPropertyTag};
use std::{fs, path::Path};
use ue_core::archive::FArchive;

pub struct UStaticMeshComponent;

impl UStaticMeshComponent {
    /// Resolve the root mesh through the actor's signed object references.
    pub fn mesh_package(path: &Path, guid: [u32; 4]) -> Result<Option<String>, String> {
        let bytes =
            fs::read(path).map_err(|e| format!("Actor {} read failed: {e}", path.display()))?;
        let package = FPackage::read(&bytes).map_err(|e| format!("Actor package failed: {e}"))?;
        for export in &package.exports {
            if package
                .object(export.class)
                .map_err(|e| format!("Actor class failed: {e}"))?
                != "StaticMeshActor"
            {
                continue;
            }
            let fields = FPropertyTag::read(&bytes, &package, export)
                .map_err(|e| format!("Actor tags failed: {e}"))?;
            let Some(id) = fields.iter().find(|f| f.name == "ActorGuid") else {
                continue;
            };
            if FArchive::new(id.data)
                .guid()
                .map_err(|e| format!("Actor identifier failed: {e}"))?
                != guid
            {
                continue;
            }
            let Some(component) = Self::reference(&fields, "RootComponent")
                .map_err(|e| format!("Actor root failed: {e}"))?
            else {
                return Ok(None);
            };
            if component <= 0 {
                return Ok(None);
            }
            let root = package
                .exports
                .get(component as usize - 1)
                .ok_or_else(|| format!("Unknown root component {component}"))?;
            if package
                .object(root.class)
                .map_err(|e| format!("Root class failed: {e}"))?
                != "StaticMeshComponent"
            {
                return Ok(None);
            }
            let props = FPropertyTag::read(&bytes, &package, root)
                .map_err(|e| format!("Mesh component tags failed: {e}"))?;
            let Some(mesh) = Self::reference(&props, "StaticMesh")
                .map_err(|e| format!("Mesh reference failed: {e}"))?
            else {
                return Ok(None);
            };
            if mesh >= 0 {
                return Ok(None);
            }
            let import = package
                .imports
                .get(mesh.unsigned_abs() as usize - 1)
                .ok_or_else(|| format!("Unknown static mesh import {mesh}"))?;
            if import.class_name != "StaticMesh" {
                return Err(format!("Unexpected mesh class {}", import.class_name));
            }
            let name = if import.outer == 0 {
                &import.package
            } else {
                package
                    .object(import.outer)
                    .map_err(|e| format!("Mesh package failed: {e}"))?
            };
            return Ok(Some(name.to_string()));
        }
        Ok(None)
    }

    /// Extract a fixed-width UObject reference or identify an omitted default.
    fn reference(fields: &[FPropertyTag<'_>], name: &str) -> Result<Option<i32>, String> {
        let Some(field) = fields.iter().find(|f| f.name == name) else {
            return Ok(None);
        };
        if field.data.len() != 4 || field.types[0] != "ObjectProperty" {
            return Err(format!("Invalid {name} object reference"));
        }
        FArchive::new(field.data)
            .i32(name)
            .map(Some)
            .map_err(|e| format!("{name} index failed: {e}"))
    }
}
