use super::resource::{FNameMap, FObjectExport, FObjectImport};
use ue_core::archive::FArchive;

#[derive(Debug, Clone, Copy)]
pub struct Table {
    pub count: usize,
    pub offset: usize,
}

impl Table {
    /// Reject implausible counts before allocating table entries.
    fn read(
        ar: &mut FArchive<'_>,
        label: &str,
        bound: usize,
        min_size: usize,
    ) -> Result<Self, String> {
        let count = ar
            .count(label)
            .map_err(|e| format!("Invalid table count: {e}"))?;
        let offset = ar
            .count(label)
            .map_err(|e| format!("Invalid table offset: {e}"))?;
        if offset > bound || count > (bound - offset) / min_size || (count != 0 && offset == 0) {
            return Err(format!(
                "{label} table outside header: count={count}, offset={offset}, bound={bound}"
            ));
        }
        Ok(Self { count, offset })
    }
}

#[derive(Debug)]
pub struct FPackageFileSummary {
    pub ue4: i32,
    pub ue5: i32,
    pub fortnite_main: Option<i32>,
    pub custom_versions: Vec<([u32; 4], i32)>,
    pub name: String,
    pub flags: u32,
    pub flags_offset: usize,
    pub header: usize,
    pub thumbnails: usize,
    pub asset_registry: usize,
    pub bulk_data_start: usize,
    pub names: Table,
    pub soft_object_paths: Table,
    pub imports: Table,
    pub exports: Table,
}

impl FPackageFileSummary {
    /// Resolve a plugin serialization version without imposing plugin dependencies on CoreUObject.
    pub fn custom_version(&self, id: [u32; 4]) -> Option<i32> {
        self.custom_versions
            .iter()
            .find_map(|&(guid, value)| (guid == id).then_some(value))
    }

    /// Skip native version records and locate the embedded asset registry in this header.
    fn registry(ar: &mut FArchive<'_>, ue5: i32, flags: u32) -> Result<usize, String> {
        let hierarchy = 8 * usize::from(ue5 >= 1018);
        let identifiers = 16 * (usize::from(ue5 < 1016) + usize::from(flags & 0x80000000 == 0));
        ar.take(hierarchy + identifiers)
            .map_err(|e| format!("Package identifiers failed: {e}"))?;
        let count = ar
            .count("generations")
            .map_err(|e| format!("Invalid generation count: {e}"))?;
        ar.take(count * 8)
            .map_err(|e| format!("Generation entries failed: {e}"))?;
        for version in ["saved", "compatible"] {
            ar.take(10)
                .map_err(|e| format!("Missing {version} engine version: {e}"))?;
            ar.string()
                .map_err(|e| format!("Invalid {version} branch: {e}"))?;
        }
        ar.take(4)
            .map_err(|e| format!("Compression flags failed: {e}"))?;
        if ar
            .count("compressed chunks")
            .map_err(|e| format!("Chunk table failed: {e}"))?
            != 0
        {
            return Err("Legacy compressed chunks are unsupported".into());
        }
        ar.take(4)
            .map_err(|e| format!("Package source failed: {e}"))?;
        let extra = ar
            .count("additional packages")
            .map_err(|e| format!("Additional package count failed: {e}"))?;
        for i in 0..extra {
            ar.string()
                .map_err(|e| format!("Additional package {i} failed: {e}"))?;
        }
        ar.count("asset registry offset")
            .map_err(|e| format!("Asset registry offset failed: {e}"))
    }

    /// Parse versioned UE editor package summaries through the import table.
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        let mut ar = FArchive::new(bytes);
        let tag = ar
            .i32("package tag")
            .map_err(|e| format!("Missing magic: {e}"))? as u32;
        if tag != 0x9e2a83c1 {
            return Err(format!("Unsupported package tag {tag:#x}"));
        }
        let packed = ar
            .i32("legacy version")
            .map_err(|e| format!("Version prefix failed: {e}"))?;
        let legacy = packed as i8;
        if !(packed < 0 || packed == 247) || !matches!(legacy, -9 | -8) {
            return Err(format!("Unsupported legacy version {packed}"));
        }
        ar.take(4)
            .map_err(|e| format!("Legacy UE3 version missing: {e}"))?;
        let ue4 = ar
            .i32("UE4 version")
            .map_err(|e| format!("UE4 package version failed: {e}"))?;
        let ue5 = ar
            .i32("UE5 version")
            .map_err(|e| format!("UE5 package version failed: {e}"))?;
        if ue4 != 522 || !(1000..=1018).contains(&ue5) {
            return Err(format!("Unsupported package versions {ue4}/{ue5}"));
        }
        ar.take(4)
            .map_err(|e| format!("Licensee version missing: {e}"))?;
        let mut header = 0;
        if ue5 >= 1016 {
            ar.take(20).map_err(|e| format!("Saved hash failed: {e}"))?;
            header = ar
                .count("header size")
                .map_err(|e| format!("Missing hashed header size: {e}"))?;
        }
        let custom = ar
            .count("custom versions")
            .map_err(|e| format!("Version map failed: {e}"))?;
        let mut fortnite_main = None;
        let mut custom_versions = Vec::new();
        for i in 0..custom {
            let guid = ar
                .guid()
                .map_err(|e| format!("Custom version {i} ID failed: {e}"))?;
            let version = ar
                .i32("version")
                .map_err(|e| format!("Custom version {i} failed: {e}"))?;
            custom_versions.push((guid, version));
            if guid == [0x601d1886, 0xac644f84, 0xaa16d3de, 0x0deac7d6]
                && fortnite_main.replace(version).is_some()
            {
                return Err("Duplicate main branch object version".into());
            }
        }
        if ue5 < 1016 {
            header = ar
                .count("header size")
                .map_err(|e| format!("Missing header size: {e}"))?;
        }
        if header > bytes.len() || header < ar.position {
            return Err(format!("Invalid header length {header}"));
        }
        let name = ar
            .string()
            .map_err(|e| format!("Package name failed: {e}"))?;
        let flags_offset = ar.position;
        let flags = ar
            .i32("flags")
            .map_err(|e| format!("Package flags failed: {e}"))? as u32;
        let names = Table::read(&mut ar, "names", header, 8)
            .map_err(|e| format!("Name map failed: {e}"))?;
        let soft_object_paths = if ue5 >= 1008 {
            Table::read(&mut ar, "soft object paths", header, 20)
                .map_err(|e| format!("Soft-object table failed: {e}"))?
        } else {
            Table {
                count: 0,
                offset: 0,
            }
        };
        if flags & 0x80000000 == 0 {
            ar.string()
                .map_err(|e| format!("Localization ID failed: {e}"))?;
        }
        ar.take(8).map_err(|e| format!("Text table failed: {e}"))?;
        let exports = Table::read(&mut ar, "exports", header, 44)
            .map_err(|e| format!("Export map failed: {e}"))?;
        let imports = Table::read(&mut ar, "imports", header, 36)
            .map_err(|e| format!("Import map failed: {e}"))?;
        let extra = 16 * usize::from(ue5 >= 1015) + 4 * usize::from(ue5 >= 1014);
        ar.take(extra + 16)
            .map_err(|e| format!("Missing dependency and metadata fields: {e}"))?;
        let thumbnails = ar
            .count("thumbnail table")
            .map_err(|e| format!("Missing thumbnail offset: {e}"))?;
        if thumbnails > header {
            return Err("Thumbnail index outside header".into());
        }
        let asset_registry = Self::registry(&mut ar, ue5, flags)
            .map_err(|e| format!("Registry location failed: {e}"))?;
        let bulk_field = ar.take(8).map_err(|e| format!("Bulk data start: {e}"))?;
        let bulk_data_start = usize::try_from(u64::from_le_bytes(
            bulk_field
                .try_into()
                .map_err(|e| format!("Bulk offset width: {e}"))?,
        ))
        .map_err(|e| format!("Bulk offset: {e}"))?;
        if asset_registry > header {
            return Err("Asset registry outside header".into());
        }
        if ar.position > header {
            return Err("Summary extends past header".into());
        }
        Ok(Self {
            ue4,
            ue5,
            fortnite_main,
            custom_versions,
            name,
            flags,
            flags_offset,
            header,
            thumbnails,
            asset_registry,
            bulk_data_start,
            soft_object_paths,
            names,
            imports,
            exports,
        })
    }
}

#[derive(Debug)]
pub struct FPackage {
    pub summary: FPackageFileSummary,
    pub names: FNameMap,
    pub imports: Vec<FObjectImport>,
    pub exports: Vec<FObjectExport>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct FSoftObjectPath {
    pub package_name: String,
    pub asset_name: String,
    pub sub_path: String,
}

impl FPackage {
    /// Resolve an indexed editor reference without loading the referenced package.
    pub fn soft_object_path(
        &self,
        bytes: &[u8],
        index: i32,
    ) -> Result<Option<FSoftObjectPath>, String> {
        if index == -1 {
            return Ok(None);
        }
        let slot = usize::try_from(index).map_err(|e| format!("Soft reference {index}: {e}"))?;
        let table = self.summary.soft_object_paths;
        if slot >= table.count {
            return Err(format!(
                "Soft reference {slot} exceeds {} entries",
                table.count
            ));
        }
        let limit = [
            self.summary.imports.offset,
            self.summary.exports.offset,
            self.summary.names.offset,
            self.summary.header,
        ]
        .into_iter()
        .filter(|&o| o > table.offset)
        .min()
        .ok_or("Invalid soft path table boundary")?;
        let mut ar = FArchive::new(
            bytes
                .get(table.offset..limit)
                .ok_or("Truncated soft path table")?,
        );
        for row in 0..=slot {
            let package_name = self
                .names
                .resolve(&mut ar)
                .map_err(|e| format!("Soft path {row} package: {e}"))?;
            let asset_name = self
                .names
                .resolve(&mut ar)
                .map_err(|e| format!("Soft path {row} asset: {e}"))?;
            let sub_path = ar
                .string()
                .map_err(|e| format!("Soft path {row} subobject: {e}"))?;
            if row == slot {
                if package_name == "None" && asset_name == "None" && sub_path.is_empty() {
                    return Ok(None);
                }
                return Ok(Some(FSoftObjectPath {
                    package_name,
                    asset_name,
                    sub_path,
                }));
            }
        }
        Err(format!("Unresolved soft reference {slot}"))
    }

    /// Resolve the name and resource tables without loading native objects.
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        let summary = FPackageFileSummary::read(bytes)
            .map_err(|e| format!("Invalid package summary: {e}"))?;
        let mut ar = FArchive::new(&bytes[..summary.header]);
        let names = FNameMap::read(&mut ar, summary.names)
            .map_err(|e| format!("Invalid name table: {e}"))?;
        let imports = FObjectImport::read(&mut ar, &summary, &names)
            .map_err(|e| format!("Invalid imports: {e}"))?;
        let exports = FObjectExport::read(&mut ar, &summary, &names)
            .map_err(|e| format!("Invalid exports: {e}"))?;
        Ok(Self {
            summary,
            names,
            imports,
            exports,
        })
    }
}
