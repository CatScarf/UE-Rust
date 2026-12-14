use core_uobject::package::FPackageFileSummary;
use std::collections::BTreeMap;
use ue_core::archive::FArchive;

#[derive(Debug, Default)]
pub struct FAssetDataTagMap {
    pub object_path: String,
    pub class_path: String,
    pub tags: BTreeMap<String, String>,
}

impl FAssetDataTagMap {
    /// Resolve the object name after any package and subobject path.
    pub fn object_name(&self) -> &str {
        self.object_path
            .rsplit(['.', ':'])
            .next()
            .unwrap_or_default()
    }

    /// Read one object record with its ordered key and value pairs.
    fn read(ar: &mut FArchive<'_>) -> Result<Self, String> {
        let object_path = ar
            .string()
            .map_err(|e| format!("Object path failed: {e}"))?;
        let class_path = ar.string().map_err(|e| format!("Class path failed: {e}"))?;
        let count = ar
            .count("tag count")
            .map_err(|e| format!("Invalid tag count: {e}"))?;
        let mut tags = BTreeMap::new();
        for i in 0..count {
            let key = ar
                .string()
                .map_err(|e| format!("Tag {i} key failed: {e}"))?;
            let value = ar
                .string()
                .map_err(|e| format!("Tag {i} value failed: {e}"))?;
            if !key.is_empty() && !value.is_empty() {
                tags.insert(key, value);
            }
        }
        Ok(Self {
            object_path,
            class_path,
            tags,
        })
    }
}

pub struct FPackageReader;

impl FPackageReader {
    /// Keep the full on-disk package size for export validation without reading bulk data.
    pub fn header(path: &std::path::Path) -> Result<(Vec<u8>, u64), String> {
        let mut file =
            std::fs::File::open(path).map_err(|e| format!("Open {}: {e}", path.display()))?;
        let length = file
            .metadata()
            .map_err(|e| format!("Stat {}: {e}", path.display()))?
            .len();
        let bytes = FPackageFileSummary::read_header(&mut file, length)
            .map_err(|e| format!("Read {} header: {e}", path.display()))?;
        Ok((bytes, length))
    }

    /// Read embedded registry entries without crossing the dependency data boundary.
    pub fn records(
        bytes: &[u8],
        summary: &FPackageFileSummary,
    ) -> Result<Vec<FAssetDataTagMap>, String> {
        if summary.asset_registry == 0 {
            return Ok(Vec::new());
        }
        let header = bytes
            .get(..summary.header)
            .ok_or("Registry header is truncated")?;
        let raw = header
            .get(summary.asset_registry..)
            .ok_or("Registry offset exceeds header")?;
        let mut ar = FArchive::new(raw);
        if summary.ue4 >= 521 && summary.flags & 0x80000000 == 0 {
            let span = ar
                .take(8)
                .map_err(|e| format!("Dependency offset failed: {e}"))?;
            let offset = i64::from_le_bytes(
                span.try_into()
                    .map_err(|e| format!("Invalid dependency offset: {e}"))?,
            );
            if offset != -1 {
                let end = usize::try_from(offset)
                    .map_err(|e| format!("Invalid dependency boundary: {e}"))?;
                let block = header
                    .get(summary.asset_registry + 8..end)
                    .ok_or_else(|| format!("Dependency boundary {end} outside registry"))?;
                ar = FArchive::new(block);
            }
        }
        let count = ar
            .count("registry object count")
            .map_err(|e| format!("Invalid registry count: {e}"))?;
        let mut entries = Vec::new();
        for i in 0..count {
            entries.push(
                FAssetDataTagMap::read(&mut ar)
                    .map_err(|e| format!("Registry record {i} failed: {e}"))?,
            );
        }
        Ok(entries)
    }
}
