use std::collections::BTreeMap;
use ue_core::archive::FArchive;

pub type Guid = [u32; 4];

/// Parsed metadata header unpacked from serialized World Partition actor descriptors.
pub struct FActorMetaHeader {
    pub label: Option<String>,
    pub is_spatially_loaded: bool,
    pub runtime_grid: Option<String>,
    pub data_layers: Vec<String>,
}

pub struct FActorDescArchive;
impl FActorDescArchive {
    const MAIN: Guid = [0x697dd581, 0xe64f41ab, 0xaa4a51ec, 0xbeb7b628];
    const RELEASE: Guid = [0xd89b5e42, 0x24bd4d46, 0x8412aca8, 0xdf641779];
    const SEASON: Guid = [0x5b4c06b7, 0x24634af8, 0x805bbf70, 0xcdf5d0dd];
    const BRANCH: Guid = [0x601d1886, 0xac644f84, 0xaa16d3de, 0x0deac7d6];

    /// Identify relative bounds or the earlier world-space box with external transforms.
    pub fn versions(ar: &mut FArchive<'_>) -> Result<(i32, i32), String> {
        let n = ar
            .count("custom versions")
            .map_err(|e| format!("Version count failed: {e}"))?;
        let mut versions = BTreeMap::new();
        for i in 0..n {
            let guid = ar
                .guid()
                .map_err(|e| format!("Version {i} identifier failed: {e}"))?;
            let v = ar
                .i32("version")
                .map_err(|e| format!("Version {i} failed: {e}"))?;
            if versions.insert(guid, v).is_some() {
                return Err(format!("Duplicate version {guid:x?}"));
            }
        }
        for (key, min) in [
            (Self::MAIN, 88),
            (Self::RELEASE, 28),
            (Self::SEASON, 10),
            (Self::BRANCH, 134),
        ] {
            if versions.get(&key).is_none_or(|&v| v < min) {
                return Err(format!(
                    "Unsupported actor version {key:x?} {:?}, requires {min}",
                    versions.get(&key)
                ));
            }
        }
        Ok((versions[&Self::BRANCH], versions[&Self::SEASON]))
    }

    /// Read a byte-sized delta marker before optional descriptor fields.
    fn changed(ar: &mut FArchive<'_>) -> Result<bool, String> {
        match ar
            .take(1)
            .map_err(|e| format!("Delta header failed: {e}"))?[0]
        {
            0 => Ok(false),
            1 => Ok(true),
            n => Err(format!("Invalid delta {n} at byte {}", ar.position - 1)),
        }
    }

    /// Advance over or extract a bool that may be inherited from a class descriptor.
    fn flag_opt(ar: &mut FArchive<'_>) -> Result<Option<bool>, String> {
        if Self::changed(ar).map_err(|e| format!("Delta boolean failed: {e}"))? {
            return ar
                .boolean()
                .map(Some)
                .map_err(|e| format!("Delta value failed: {e}"));
        }
        Ok(None)
    }

    /// Advance over a bool that may be inherited from a class descriptor.
    fn flag(ar: &mut FArchive<'_>) -> Result<(), String> {
        Self::flag_opt(ar).map(|_| ())
    }

    /// Read a name that can inherit its default value.
    fn name(ar: &mut FArchive<'_>) -> Result<Option<String>, String> {
        if Self::changed(ar).map_err(|e| format!("Delta name failed: {e}"))? {
            return ar
                .string()
                .map(Some)
                .map_err(|e| format!("Name string failed: {e}"));
        }
        Ok(None)
    }

    /// Extract spatial loading, grid name, data layers, and label from descriptor metadata.
    pub fn metadata(ar: &mut FArchive<'_>) -> Result<FActorMetaHeader, String> {
        let is_spatially_loaded = Self::flag_opt(ar)
            .map_err(|e| format!("Spatial loading failed: {e}"))?
            .unwrap_or(true);
        let runtime_grid = Self::name(ar).map_err(|e| format!("Runtime grid failed: {e}"))?;
        Self::flag(ar).map_err(|e| format!("Editor-only flag failed: {e}"))?;
        Self::flag(ar).map_err(|e| format!("Runtime-only flag failed: {e}"))?;
        for kind in ["references", "editor references"] {
            let count = ar
                .count(kind)
                .map_err(|e| format!("Reference count failed: {e}"))?;
            ar.take(count * 16)
                .map_err(|e| format!("Invalid {kind}: {e}"))?;
        }
        let mut data_layers = Vec::new();
        for kind in ["tags", "data layers"] {
            if Self::changed(ar).map_err(|e| format!("Invalid {kind} marker: {e}"))? {
                let count = ar
                    .count(kind)
                    .map_err(|e| format!("Invalid {kind} count: {e}"))?;
                for i in 0..count {
                    let s = ar
                        .string()
                        .map_err(|e| format!("Failed {kind} entry {i}: {e}"))?;
                    if kind == "data layers" && !s.is_empty() && s != "None" {
                        data_layers.push(s);
                    }
                }
            }
        }
        Self::flag(ar).map_err(|e| format!("Data layer mode failed: {e}"))?;
        let label = Self::name(ar).map_err(|e| format!("Actor label failed: {e}"))?;
        Ok(FActorMetaHeader {
            label,
            is_spatially_loaded,
            runtime_grid,
            data_layers,
        })
    }

    /// Advance to the actor label across grid, reference and data layer records.
    pub fn label(ar: &mut FArchive<'_>) -> Result<Option<String>, String> {
        Self::metadata(ar).map(|m| m.label)
    }

    /// Read the attachment GUID and flags after the optional HLOD path.
    pub fn parent(ar: &mut FArchive<'_>, version: i32) -> Result<(Guid, [bool; 3]), String> {
        Self::flag(ar).map_err(|e| format!("HLOD flag failed: {e}"))?;
        if Self::changed(ar).map_err(|e| format!("HLOD path marker failed: {e}"))? {
            for field in ["package", "asset", "subpath"] {
                ar.string()
                    .map_err(|e| format!("HLOD {field} failed: {e}"))?;
            }
        }
        ar.string()
            .map_err(|e| format!("Folder path failed: {e}"))?;
        let parent = ar.guid().map_err(|e| format!("Parent ID failed: {e}"))?;
        let mut flags = [false; 3];
        if version >= 271 {
            for flag in &mut flags {
                *flag = ar
                    .boolean()
                    .map_err(|e| format!("Absolute transform flag failed: {e}"))?;
            }
        }
        Ok((parent, flags))
    }
}
