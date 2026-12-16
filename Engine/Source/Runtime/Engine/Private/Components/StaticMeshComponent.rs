use core_uobject::{package::FPackage, property::FPropertyTag};
use std::{fs, path::Path};
use ue_core::archive::FArchive;

#[derive(Clone)]
pub struct UStaticMeshComponent {
    pub primitive: crate::primitive_component::UPrimitiveComponent,
    pub root: crate::scene_component::USceneComponent,
    pub mesh: String,
    pub(crate) export: i32,
    pub(crate) body: crate::body_instance::FBodyInstance,
    pub overrides: Vec<Option<String>>,
}

impl UStaticMeshComponent {
    /// Resolve the root mesh through the actor's signed object references.
    pub fn read(path: &Path, guid: [u32; 4]) -> Result<Option<Self>, String> {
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
            return Self::from_fields(&bytes, &package, &root.name, &props)
                .map_err(|e| format!("Mesh {}: {e}", root.name));
        }
        Ok(None)
    }

    /// Resolve a mesh using an already decoded component in the owning level package.
    pub(crate) fn from_fields(
        bytes: &[u8],
        package: &FPackage,
        root: &str,
        props: &[FPropertyTag<'_>],
    ) -> Result<Option<Self>, String> {
        let Some(mesh) = Self::reference(props, "StaticMesh")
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
        let overrides = Self::overrides(bytes, package, props)
            .map_err(|e| format!("Read {root} overrides: {e}"))?;
        Ok(Some(Self {
            primitive: crate::primitive_component::UPrimitiveComponent::from_mesh_fields(
                package, props,
            )
            .map_err(|e| format!("Read root mesh lighting on {root}: {e}"))?,
            root: crate::scene_component::USceneComponent::static_mesh_root(
                root.to_owned(),
                package,
                props,
            )
            .map_err(|e| format!("Read actor root {root}: {e}"))?,
            mesh: name.to_owned(),
            export: 0,
            body: crate::body_instance::FBodyInstance::read(package, props)
                .map_err(|e| format!("Root body: {e}"))?,
            overrides,
        }))
    }

    /// Resolve explicit component overrides independently from the inherited mesh reference.
    pub(crate) fn overrides(
        bytes: &[u8],
        package: &FPackage,
        props: &[FPropertyTag<'_>],
    ) -> Result<Vec<Option<String>>, String> {
        Self::material_indices(props)
            .map_err(|e| format!("Override indices: {e}"))?
            .into_iter()
            .enumerate()
            .map(|(i, index)| {
                Self::material_package(bytes, package, index)
                    .map_err(|e| format!("Override {i}: {e}"))
            })
            .collect()
    }

    /// Preserve the signed material references before resolving their parent packages.
    pub(crate) fn material_indices(props: &[FPropertyTag<'_>]) -> Result<Vec<i32>, String> {
        let mut overrides = Vec::new();
        if let Some(field) = props.iter().find(|p| p.name == "OverrideMaterials") {
            if field
                .types
                .get(1)
                .is_none_or(|kind| kind != "ObjectProperty")
            {
                return Err("Expected material object references".into());
            }
            let mut ar = FArchive::new(field.data);
            let count = ar
                .count("overrides")
                .map_err(|e| format!("Override count failed: {e}"))?;
            if count.checked_mul(4) != Some(field.data.len() - 4) {
                return Err("Invalid material array length".into());
            }
            for i in 0..count {
                let index = ar
                    .i32("material")
                    .map_err(|e| format!("Override {i} failed: {e}"))?;
                overrides.push(index);
            }
        }
        Ok(overrides)
    }

    /// Follow transient level material instances to their persistent parent interface.
    fn material_package(
        bytes: &[u8],
        package: &FPackage,
        mut index: i32,
    ) -> Result<Option<String>, String> {
        let mut seen = std::collections::BTreeSet::new();
        while index > 0 {
            if !seen.insert(index) {
                return Err(format!("Material parent cycle at export {index}"));
            }
            let export = package
                .exports
                .get(index as usize - 1)
                .ok_or_else(|| format!("Unknown material export {index}"))?;
            let class = package
                .object(export.class)
                .map_err(|e| format!("Read material class: {e}"))?;
            if !matches!(
                class,
                "MaterialInstanceDynamic" | "MaterialInstanceConstant"
            ) {
                return Err(format!(
                    "Unsupported local interface {} ({class})",
                    export.name
                ));
            }
            let tags = FPropertyTag::read(bytes, package, export)
                .map_err(|e| format!("Read {}: {e}", export.name))?;
            index = Self::reference(&tags, "Parent")
                .map_err(|e| format!("Parent of {}: {e}", export.name))?
                .ok_or_else(|| format!("Missing material parent on {}", export.name))?;
        }
        package
            .imported_package(index)
            .map(|path| path.map(str::to_owned))
            .map_err(|e| format!("Material import {index}: {e}"))
    }

    /// Extract a fixed-width UObject reference or identify an omitted default.
    fn reference(fields: &[FPropertyTag<'_>], name: &str) -> Result<Option<i32>, String> {
        let Some(field) = fields.iter().find(|f| f.name == name) else {
            return Ok(None);
        };
        field
            .object_index()
            .map(Some)
            .map_err(|e| format!("{name} index failed: {e}"))
    }
}
