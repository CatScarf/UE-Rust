use super::{FTransaction, UTransBuffer};
use std::collections::BTreeMap;
use std::hash::BuildHasher;
use ue_engine::{UWorld, actor_folder::UActorFolder, partition::UWorldPartition};

type Guid = [u32; 4];

pub(super) struct FolderEdit {
    pub guid: Guid,
    saved: Option<UActorFolder>,
    pub actors: BTreeMap<usize, Guid>,
}

impl FolderEdit {
    /// Allocate a random version-four identity in Unreal's four-word GUID order.
    fn new_guid(partition: &UWorldPartition) -> Guid {
        loop {
            let random = std::collections::hash_map::RandomState::new();
            let a = random.hash_one(0u8);
            let b = random.hash_one(1u8);
            let id = [
                (a >> 32) as u32,
                (a as u32 & 0xffff0fff) | 0x4000,
                ((b >> 32) as u32 & 0x3fffffff) | 0x80000000,
                b as u32,
            ];
            if !partition.folders.contains_key(&id) {
                return id;
            }
        }
    }

    /// Exchange the folder and all moved descriptors only after checking every target.
    pub fn exchange(&mut self, world: &mut UWorld) -> Result<(), String> {
        let p = world.partition.as_mut().ok_or("Missing actor partition")?;
        if self.actors.keys().any(|&i| i >= p.actors.len()) {
            return Err("Missing actor in folder transaction".into());
        }
        self.saved = match self.saved.take() {
            Some(folder) => p.folders.insert(self.guid, folder),
            None => Some(
                p.folders
                    .remove(&self.guid)
                    .ok_or("Missing created folder")?,
            ),
        };
        for (&i, folder) in &mut self.actors {
            std::mem::swap(&mut p.actors[i].folder, folder);
        }
        Ok(())
    }

    /// Compare sibling paths using case-insensitive folder names.
    fn exists(p: &UWorldPartition, parent: Guid, label: &str) -> bool {
        let name = label.to_lowercase();
        p.folders
            .values()
            .any(|f| !f.deleted && f.parent == parent && f.label.to_lowercase() == name)
    }
}

impl UTransBuffer {
    /// Track external folder and actor packages in a single transaction.
    fn edit_folder(&mut self, world: &mut UWorld, mut change: FolderEdit) -> Result<(), String> {
        self.end(world);
        change
            .exchange(world)
            .map_err(|e| format!("Edit actor folder: {e}"))?;
        *self.dirty_folders.entry(change.guid).or_default() += 1;
        for &i in change.actors.keys() {
            *self.dirty_actors.entry(i).or_default() += 1;
        }
        self.record(FTransaction::Folder(change));
        world.modified = true;
        Ok(())
    }

    /// Create a unique child of the common selection path and move attached descendants too.
    pub fn create_folder(
        &mut self,
        world: &mut UWorld,
        selected: &[usize],
        folder: Option<Guid>,
        hierarchy: &scene_outliner::FActorHierarchy,
    ) -> Result<Guid, String> {
        let p = world.partition.as_ref().ok_or("Missing folder hierarchy")?;
        let mut common = folder;
        let guid = FolderEdit::new_guid(p);
        let mut actors = BTreeMap::new();
        for &i in selected {
            let actor = p
                .actors
                .get(i)
                .ok_or_else(|| format!("Missing selected actor {i}"))?;
            common = Some(if common.is_none_or(|parent| parent == actor.folder) {
                actor.folder
            } else {
                [0; 4]
            });
            for child in hierarchy.descendants(scene_outliner::Item::Actor(i)) {
                actors.insert(child, guid);
            }
        }
        let parent = common.unwrap_or_default();
        let pattern = slate_core::FText::localized(
            "FActorFolders",
            "DefaultFolderNamePattern",
            "NewFolder{0}",
        );
        let label = (1..=u32::MAX)
            .map(|i| pattern.replace("{0}", &i.to_string()))
            .find(|s| !FolderEdit::exists(p, parent, s))
            .ok_or("Exhausted folder names")?;
        let saved = Some(UActorFolder {
            guid,
            parent,
            label,
            expanded: true,
            deleted: false,
        });
        self.edit_folder(
            world,
            FolderEdit {
                guid,
                saved,
                actors,
            },
        )
        .map_err(|e| format!("Create folder: {e}"))?;
        Ok(guid)
    }

    /// Use the Scene Outliner validation rules for both live feedback and commit.
    pub fn validate_folder(world: &UWorld, guid: Guid, name: &str) -> Result<(), String> {
        let p = world.partition.as_ref().ok_or("Missing folder hierarchy")?;
        let folder = p.folders.get(&guid).ok_or("Missing folder to rename")?;
        let error =
            |key, text| slate_core::FText::localized("SceneOutlinerHelpers", key, text).to_owned();
        if name.is_empty() {
            return Err(error(
                "RenameFailed_LeftBlank",
                "Names cannot be left blank",
            ));
        }
        if name.encode_utf16().count() >= 1024 {
            return Err(error(
                "RenameFailed_TooLong",
                "Names must be less than {CharCount} characters long.",
            )
            .replace("{CharCount}", "1024"));
        }
        if name == folder.label {
            return Ok(());
        }
        if name.contains(['/', '\\']) {
            return Err(error(
                "RenameFailed_InvalidChar",
                "Folder names cannot contain / or \\.",
            ));
        }
        if FolderEdit::exists(p, folder.parent, name) {
            return Err(error(
                "RenameFailed_AlreadyExists",
                "A folder with this name already exists at this level",
            ));
        }
        Ok(())
    }

    /// Exchange the validated label while preserving identity.
    pub fn rename_folder(
        &mut self,
        world: &mut UWorld,
        guid: Guid,
        name: &str,
    ) -> Result<(), String> {
        let p = world.partition.as_ref().ok_or("Missing folder hierarchy")?;
        let folder = p.folders.get(&guid).ok_or("Missing folder to rename")?;
        if name == folder.label {
            return Ok(());
        }
        Self::validate_folder(world, guid, name).map_err(|e| format!("Validate folder: {e}"))?;
        let saved = Some(UActorFolder {
            label: name.to_owned(),
            ..*folder
        });
        self.edit_folder(
            world,
            FolderEdit {
                guid,
                saved,
                actors: BTreeMap::new(),
            },
        )
        .map_err(|e| format!("Rename folder: {e}"))
    }
}
