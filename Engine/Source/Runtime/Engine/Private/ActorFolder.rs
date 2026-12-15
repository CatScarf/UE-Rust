use asset_registry::FAssetData;
use std::collections::{BTreeMap, BTreeSet};

type Guid = [u32; 4];

#[derive(Debug)]
pub struct UActorFolder {
    pub guid: Guid,
    pub label: String,
    pub parent: Guid,
    pub expanded: bool,
    pub deleted: bool,
}

impl UActorFolder {
    /// Intern legacy FName paths as level-local tree edges without writing synthetic IDs to disk.
    pub(crate) fn intern_path(
        folders: &mut BTreeMap<Guid, Self>,
        edges: &mut BTreeMap<(Guid, String), Guid>,
        path: &str,
    ) -> Result<Guid, String> {
        let mut parent = [0; 4];
        for label in path.split('/').filter(|part| !part.is_empty()) {
            let key = (parent, label.to_lowercase());
            if let Some(id) = edges.get(&key) {
                parent = *id;
                continue;
            }
            let serial = u32::try_from(folders.len() + 1)
                .map_err(|e| format!("Folder index for {path}: {e}"))?;
            let guid = [0, 0, 0, serial];
            if folders.contains_key(&guid) {
                return Err(format!("Folder identity collision in {path}"));
            }
            folders.insert(
                guid,
                Self {
                    guid,
                    label: label.to_owned(),
                    parent,
                    expanded: true,
                    deleted: false,
                },
            );
            edges.insert(key, guid);
            parent = guid;
        }
        Ok(parent)
    }

    /// Parse four GUID words in the order used by registry tags.
    fn guid(text: &str) -> Result<Guid, String> {
        if text.len() != 32 || !text.is_ascii() {
            return Err(format!("Invalid actor folder identifier {text}"));
        }
        let mut result = [0; 4];
        for (i, word) in result.iter_mut().enumerate() {
            *word = u32::from_str_radix(&text[i * 8..i * 8 + 8], 16)
                .map_err(|e| format!("Folder ID word {i} failed: {e}"))?;
        }
        Ok(result)
    }

    /// Read the folder identity and persisted hierarchy state from the external object.
    fn read(tags: &BTreeMap<String, String>) -> Result<Self, String> {
        let tag = |key: &str| tags.get(key).ok_or_else(|| format!("Missing {key}"));
        let flag = |key: &str| match tags.get(key).map(String::as_str) {
            Some("0") => Ok(false),
            Some("1") => Ok(true),
            other => Err(format!("Invalid {key}: {other:?}")),
        };
        let guid = Self::guid(tag("FolderGuid").map_err(|e| format!("Identity failed: {e}"))?)
            .map_err(|e| format!("Folder GUID failed: {e}"))?;
        if guid == [0; 4] {
            return Err("Null actor folder ID".into());
        }
        let parent =
            Self::guid(tag("ParentFolderGuid").map_err(|e| format!("Parent failed: {e}"))?)
                .map_err(|e| format!("Parent GUID failed: {e}"))?;
        let label = tag("FolderLabel")
            .map_err(|e| format!("Actor folder name failed: {e}"))?
            .clone();
        let expanded =
            flag("FolderInitiallyExpanded").map_err(|e| format!("Expansion state failed: {e}"))?;
        let deleted = flag("FolderIsDeleted").map_err(|e| format!("Deletion state failed: {e}"))?;
        Ok(Self {
            guid,
            label,
            parent,
            expanded,
            deleted,
        })
    }

    /// Mount only the current map's external folders and reject ambiguous or cyclic identities.
    pub fn load(assets: &[FAssetData], path: &str) -> Result<BTreeMap<Guid, Self>, String> {
        let prefix = format!("/Game/__ExternalObjects__/{path}/");
        let mut folders = BTreeMap::new();
        for asset in assets
            .iter()
            .filter(|a| a.package_name.starts_with(&prefix))
        {
            for record in &asset.records {
                if record.class_path.rsplit('.').next() != Some("ActorFolder") {
                    continue;
                }
                let folder = Self::read(&record.tags)
                    .map_err(|e| format!("{} folder failed: {e}", asset.package_name))?;
                if folders.insert(folder.guid, folder).is_some() {
                    return Err(format!("Duplicate actor folder in {}", asset.package_name));
                }
            }
        }
        let mut done = BTreeSet::new();
        for folder in folders.values() {
            let mut visited = BTreeSet::new();
            let mut current = folder.guid;
            while current != [0; 4] && !done.contains(&current) {
                if !visited.insert(current) {
                    return Err(format!("Actor folder cycle at {}", folder.label));
                }
                let Some(entry) = folders.get(&current) else {
                    break;
                };
                current = entry.parent;
            }
            done.extend(visited);
        }
        Ok(folders)
    }
}
