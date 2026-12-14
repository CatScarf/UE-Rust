use core_uobject::{package::FPackage, property::FPropertyTag};
use ue_core::archive::FArchive;
#[derive(Debug, Clone, core_uobject_macros::UClass)]
pub struct AActor {
    pub label: String,
    pub location: [f32; 3],
    pub size: [f32; 3],
    pub visible: bool,
}

impl AActor {
    /// Resolve a typed local root by the external actor GUID.
    pub(crate) fn root_fields<'a>(
        bytes: &'a [u8],
        guid: [u32; 4],
        actor_class: &str,
        component_class: &str,
    ) -> Result<Vec<FPropertyTag<'a>>, String> {
        let package = FPackage::read(bytes).map_err(|e| format!("Actor package failed: {e}"))?;
        Self::root_fields_in(&package, bytes, guid, actor_class, component_class)
            .map_err(|e| format!("Read {actor_class} root: {e}"))
    }

    /// Reuse a parsed package when component properties also reference its name map.
    pub(crate) fn root_fields_in<'a>(
        package: &FPackage,
        bytes: &'a [u8],
        guid: [u32; 4],
        actor_class: &str,
        component_class: &str,
    ) -> Result<Vec<FPropertyTag<'a>>, String> {
        let tags = Self::actor_fields(package, bytes, guid, actor_class)
            .map_err(|e| format!("Resolve {actor_class} root owner: {e}"))?;
        let root = tags
            .iter()
            .find(|p| p.name == "RootComponent")
            .ok_or("Missing actor root")?
            .object_index()
            .map_err(|e| format!("Actor root failed: {e}"))?;
        if root <= 0 {
            return Err(format!("Expected local actor root, got {root}"));
        }
        let component = package
            .exports
            .get(root as usize - 1)
            .ok_or("Missing actor component")?;
        if package
            .object(component.class)
            .map_err(|e| format!("Actor type failed: {e}"))?
            != component_class
        {
            return Err("Unexpected actor root class".into());
        }
        FPropertyTag::read(bytes, package, component)
            .map_err(|e| format!("{component_class} tags failed: {e}"))
    }

    /// Select an external actor export by native class and persistent identifier.
    pub(crate) fn actor_fields<'a>(
        package: &FPackage,
        bytes: &'a [u8],
        guid: [u32; 4],
        actor_class: &str,
    ) -> Result<Vec<FPropertyTag<'a>>, String> {
        for export in &package.exports {
            if package
                .object(export.class)
                .map_err(|e| format!("Actor class failed: {e}"))?
                != actor_class
            {
                continue;
            }
            let tags = FPropertyTag::read(bytes, package, export)
                .map_err(|e| format!("Actor tags failed: {e}"))?;
            let Some(id) = tags.iter().find(|p| p.name == "ActorGuid") else {
                continue;
            };
            if FArchive::new(id.data)
                .guid()
                .map_err(|e| format!("Actor GUID failed: {e}"))?
                != guid
            {
                continue;
            }
            return Ok(tags);
        }
        Err(format!("Missing {actor_class} {guid:x?}"))
    }
}
