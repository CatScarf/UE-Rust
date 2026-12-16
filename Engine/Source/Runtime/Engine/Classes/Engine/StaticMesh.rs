use core_uobject::{package::FPackage, property::FPropertyTag};
use ue_core::archive::FArchive;

/// The serialized map combines a source LOD and a section in a single word.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
#[repr(transparent)]
pub struct FMeshMaterialKey(u32);

impl FMeshMaterialKey {
    /// Pack the two native sixteen-bit indices.
    pub fn new(lod: u16, section: u16) -> Self {
        Self((u32::from(lod) << 16) | u32::from(section))
    }

    /// Recover the corresponding section of LOD zero.
    fn base(self) -> Self {
        Self(self.0 & 0xffff)
    }
}

/// Per-section overrides are independent of the material assigned to a component.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FMeshSectionInfo {
    pub material_index: i32,
    pub enable_collision: bool,
    pub cast_shadow: bool,
    pub visible_in_ray_tracing: bool,
    pub affect_distance_field_lighting: bool,
    pub force_opaque: bool,
}

impl Default for FMeshSectionInfo {
    /// Supply the native constructor defaults for omitted property tags.
    fn default() -> Self {
        Self {
            material_index: 0,
            enable_collision: true,
            cast_shadow: true,
            visible_in_ray_tracing: true,
            affect_distance_field_lighting: true,
            force_opaque: false,
        }
    }
}

impl FMeshSectionInfo {
    /// Decode tagged section properties before applying any component overrides.
    fn read(fields: &[FPropertyTag<'_>]) -> Result<Self, String> {
        let mut info = Self::default();
        for tag in fields {
            let enabled = tag.flags & 16 != 0;
            match tag.name.as_str() {
                "MaterialIndex" => {
                    info.material_index = FArchive::new(tag.data)
                        .i32("MaterialIndex")
                        .map_err(|e| format!("Decode section material slot: {e}"))?
                }
                "bEnableCollision" => info.enable_collision = enabled,
                "bCastShadow" => info.cast_shadow = enabled,
                "bVisibleInRayTracing" => info.visible_in_ray_tracing = enabled,
                "bAffectDistanceFieldLighting" => info.affect_distance_field_lighting = enabled,
                "bForceOpaque" => info.force_opaque = enabled,
                _ => {}
            }
        }
        Ok(info)
    }
}

#[derive(Default)]
pub struct FMeshSectionInfoMap {
    entries: std::collections::HashMap<FMeshMaterialKey, FMeshSectionInfo>,
}

impl FMeshSectionInfoMap {
    /// Look up the exact LOD, then inherit an authored base section.
    pub fn find(&self, key: FMeshMaterialKey) -> Option<FMeshSectionInfo> {
        self.entries
            .get(&key)
            .or_else(|| self.entries.get(&key.base()))
            .copied()
    }

    /// Resolve the section-index material default only when neither level was authored.
    pub fn get(&self, key: FMeshMaterialKey) -> FMeshSectionInfo {
        self.find(key).unwrap_or_else(|| FMeshSectionInfo {
            material_index: key.base().0 as i32,
            ..Default::default()
        })
    }

    /// Replace a single authored entry while retaining inherited sections.
    pub fn set(&mut self, key: FMeshMaterialKey, info: FMeshSectionInfo) {
        self.entries.insert(key, info);
    }

    /// Read removal keys and tagged map entries without allocating from an unchecked count.
    pub(crate) fn read(fields: &[FPropertyTag<'_>], package: &FPackage) -> Result<Self, String> {
        let mut result = Self::default();
        let Some(section) = fields.iter().find(|tag| tag.name == "SectionInfoMap") else {
            return Ok(result);
        };
        let version = package.summary.property_version();
        let tags = FPropertyTag::fields(&mut FArchive::new(section.data), &package.names, version)
            .map_err(|e| format!("Decode section info map: {e}"))?;
        let Some(tag) = tags.iter().find(|entry| entry.name == "Map") else {
            return Ok(result);
        };
        let mut ar = FArchive::new(tag.data);
        let removed = ar
            .count("Removed sections")
            .map_err(|e| format!("Read section removals: {e}"))?;
        ar.take(
            removed
                .checked_mul(4)
                .ok_or("Section removal size overflow")?,
        )
        .map_err(|e| format!("Skip deleted mesh section keys: {e}"))?;
        let count = ar
            .count("Mesh sections")
            .map_err(|e| format!("Read section count: {e}"))?;
        for i in 0..count {
            let key = FMeshMaterialKey(
                ar.i32("Section key")
                    .map_err(|e| format!("Read section {i}: {e}"))? as u32,
            );
            let value = FPropertyTag::fields(&mut ar, &package.names, version)
                .map_err(|e| format!("Decode section {key:?}: {e}"))?;
            let info = FMeshSectionInfo::read(&value)
                .map_err(|e| format!("Read section flags for {key:?}: {e}"))?;
            result.set(key, info);
        }
        if ar.position != tag.data.len() {
            return Err(format!(
                "Section map consumed {} of {} bytes",
                ar.position,
                tag.data.len()
            ));
        }
        Ok(result)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FStaticMaterial {
    pub name: String,
    pub imported_name: String,
    pub interface: Option<String>,
}

impl FStaticMaterial {
    /// Read mesh slot identities and material interface imports in serialized order.
    pub fn read(bytes: &[u8], package: &FPackage) -> Result<Vec<Self>, String> {
        let asset = package
            .exports
            .iter()
            .find(|e| e.asset && e.outer == 0 && package.object(e.class) == Ok("StaticMesh"))
            .ok_or("Missing mesh asset")?;
        let fields = FPropertyTag::read(bytes, package, asset)
            .map_err(|e| format!("Static mesh tags failed: {e}"))?;
        Self::from_tags(&fields, package).map_err(|e| format!("Decode mesh material slots: {e}"))
    }

    /// Resolve static material names from a shared source model header.
    pub(crate) fn from_tags(
        fields: &[FPropertyTag<'_>],
        package: &FPackage,
    ) -> Result<Vec<Self>, String> {
        let Some(array) = fields.iter().find(|v| v.name == "StaticMaterials") else {
            return Ok(Vec::new());
        };
        let items = array
            .structures(
                &package.names,
                package.summary.property_version(),
                "StaticMaterial",
            )
            .map_err(|e| format!("Static material list failed: {e}"))?;
        let mut slots = Vec::new();
        for props in items {
            let field = |name: &str| props.iter().find(|p| p.name == name);
            let read = |name: &str| match field(name) {
                Some(prop) => package
                    .names
                    .resolve(&mut FArchive::new(prop.data))
                    .map_err(|e| format!("{name} failed: {e}")),
                None => Ok(String::new()),
            };
            let interface = if let Some(prop) = field("MaterialInterface") {
                let index = prop
                    .object_index()
                    .map_err(|e| format!("Interface index failed: {e}"))?;
                package
                    .imported_package(index)
                    .map_err(|e| format!("Interface import failed: {e}"))?
                    .map(str::to_owned)
            } else {
                None
            };
            slots.push(Self {
                name: read("MaterialSlotName").map_err(|e| format!("Slot failed: {e}"))?,
                imported_name: read("ImportedMaterialSlotName")
                    .map_err(|e| format!("Import name failed: {e}"))?,
                interface,
            });
        }
        Ok(slots)
    }

    /// Share one surface across sections only when every group resolves to the same package.
    pub fn shared_surface<'a>(
        slots: &'a [Self],
        overrides: &'a [Option<String>],
        groups: &[String],
        default_surface: Option<&'a str>,
    ) -> Option<&'a str> {
        let resolve = |group: &str| Self::resolve(slots, overrides, group).or(default_surface);
        let first = resolve(groups.first().map_or("", String::as_str))?;
        groups
            .iter()
            .skip(1)
            .all(|name| resolve(name) == Some(first))
            .then_some(first)
    }

    /// Match the imported slot before consulting its current display name.
    pub fn slot_index(slots: &[Self], group: &str) -> Option<usize> {
        let index = if slots.len() == 1 {
            0
        } else {
            if group.is_empty() {
                return None;
            }
            slots
                .iter()
                .position(|s| s.imported_name.eq_ignore_ascii_case(group))
                .or_else(|| {
                    slots
                        .iter()
                        .position(|s| s.name.eq_ignore_ascii_case(group))
                })?
        };
        Some(index)
    }

    /// Resolve a source polygon group's imported slot before considering component overrides.
    pub fn resolve<'a>(
        slots: &'a [Self],
        overrides: &'a [Option<String>],
        group: &str,
    ) -> Option<&'a str> {
        let index = Self::slot_index(slots, group)?;
        overrides
            .get(index)
            .and_then(Option::as_deref)
            .or(slots[index].interface.as_deref())
    }
}
