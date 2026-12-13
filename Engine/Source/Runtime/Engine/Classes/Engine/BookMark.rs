use core_uobject::{package::FPackage, property::FPropertyTag};
use ue_core::archive::FArchive;

#[derive(Clone, Copy, Debug, core_uobject_macros::UClass)]
pub struct UBookMark {
    pub location: [f32; 3],
    pub rotation: [f32; 3],
}

impl UBookMark {
    pub const MAPPED: usize = 10;

    /// Read indexed camera references from the persistent level's world settings.
    pub fn read(bytes: &[u8]) -> Result<[Option<Self>; Self::MAPPED], String> {
        let package = FPackage::read(bytes).map_err(|e| format!("Bookmark package failed: {e}"))?;
        let mut slots = [None; Self::MAPPED];
        for level in package
            .exports
            .iter()
            .filter(|e| e.name == "PersistentLevel")
        {
            if package
                .object(level.class)
                .map_err(|e| format!("Level class failed: {e}"))?
                != "Level"
            {
                continue;
            }
            let fields = FPropertyTag::read(bytes, &package, level)
                .map_err(|e| format!("Level settings link failed: {e}"))?;
            let Some(settings) = fields.iter().find(|f| f.name == "WorldSettings") else {
                continue;
            };
            let index = settings
                .object_index()
                .map_err(|e| format!("Settings index failed: {e}"))?;
            let settings = Self::local_fields(bytes, &package, index, "WorldSettings")
                .map_err(|e| format!("World settings failed: {e}"))?;
            let Some(array) = settings.iter().find(|f| f.name == "BookmarkArray") else {
                continue;
            };
            let links = Self::links(array).map_err(|e| format!("Bookmark array failed: {e}"))?;
            for (slot, id) in links.into_iter().enumerate() {
                if id == 0 {
                    continue;
                }
                let fields = Self::local_fields(bytes, &package, id, "BookMark")
                    .map_err(|e| format!("Bookmark {slot} export failed: {e}"))?;
                slots[slot] = Some(
                    Self::from_fields(&fields)
                        .map_err(|e| format!("Bookmark {slot} data failed: {e}"))?,
                );
            }
            break;
        }
        Ok(slots)
    }

    /// Validate the object array length before reading the keyboard-accessible entries.
    pub fn links(array: &FPropertyTag<'_>) -> Result<[i32; Self::MAPPED], String> {
        if array.types.first().map(String::as_str) != Some("ArrayProperty")
            || array.types.get(1).map(String::as_str) != Some("ObjectProperty")
        {
            return Err("Expected a bookmark object array".into());
        }
        let mut ar = FArchive::new(array.data);
        let count = ar
            .count("bookmark count")
            .map_err(|e| format!("Invalid bookmark count: {e}"))?;
        if count.checked_mul(4) != Some(array.data.len() - ar.position) {
            return Err(format!("Bookmark payload does not match {count} entries"));
        }
        let mut links = [0; Self::MAPPED];
        for link in links.iter_mut().take(count) {
            *link = ar
                .i32("bookmark")
                .map_err(|e| format!("Bookmark reference failed: {e}"))?;
        }
        Ok(links)
    }

    /// Resolve a local object with a verified export class.
    fn local_fields<'a>(
        bytes: &'a [u8],
        package: &FPackage,
        id: i32,
        class: &str,
    ) -> Result<Vec<FPropertyTag<'a>>, String> {
        if id <= 0 {
            return Err(format!("Expected local {class}, found {id}"));
        }
        let export = package
            .exports
            .get(id as usize - 1)
            .ok_or_else(|| format!("Missing {class} export {id}"))?;
        let kind = package
            .object(export.class)
            .map_err(|e| format!("Class lookup failed: {e}"))?;
        if kind != class {
            return Err(format!("Expected {class}, found {kind}"));
        }
        FPropertyTag::read(bytes, package, export)
            .map_err(|e| format!("Failed to read {class}: {e}"))
    }

    /// Decode a large-world perspective pose from bookmark properties.
    pub fn from_fields(fields: &[FPropertyTag<'_>]) -> Result<Self, String> {
        Ok(Self {
            location: crate::FLevelViewportInfo::vector(fields, "Location", "Vector")
                .map_err(|e| format!("Bookmark location failed: {e}"))?,
            rotation: crate::FLevelViewportInfo::vector(fields, "Rotation", "Rotator")
                .map_err(|e| format!("Bookmark rotation failed: {e}"))?,
        })
    }
}
