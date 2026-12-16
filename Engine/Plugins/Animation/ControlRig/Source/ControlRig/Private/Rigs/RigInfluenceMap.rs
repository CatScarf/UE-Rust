use crate::rig_hierarchy_defines::FRigElementKey;
use std::collections::BTreeMap;

/// Single source-to-affected list entry matching UE 6 FRigInfluenceEntry.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigInfluenceEntry {
    pub source: FRigElementKey,
    pub affected_list: Vec<FRigElementKey>,
}

impl FRigInfluenceEntry {
    /// Construct an influence entry for `source`.
    pub fn new(source: FRigElementKey) -> Self {
        Self {
            source,
            affected_list: Vec::new(),
        }
    }

    /// Append `key` to `affected_list` if not already present.
    pub fn add_unique(&mut self, key: FRigElementKey) -> bool {
        if self.affected_list.contains(&key) {
            return false;
        }
        self.affected_list.push(key);
        true
    }

    /// Remove `key` from `affected_list`.
    pub fn remove(&mut self, key: &FRigElementKey) {
        self.affected_list.retain(|k| k != key);
    }

    /// Merge another entry with the same source key into this entry.
    pub fn merge(&mut self, other: &Self) -> bool {
        if other.source != self.source {
            return false;
        }
        for key in &other.affected_list {
            self.add_unique(key.clone());
        }
        true
    }

    /// Remove any occurrence of `key` when an element is deleted.
    pub fn on_key_removed(&mut self, key: &FRigElementKey) {
        self.remove(key);
    }

    /// Update source and affected references when an element is renamed.
    pub fn on_key_renamed(&mut self, old_key: &FRigElementKey, new_key: &FRigElementKey) {
        if &self.source == old_key {
            self.source = new_key.clone();
        }
        for elem in &mut self.affected_list {
            if elem == old_key {
                *elem = new_key.clone();
            }
        }
    }
}

/// Editable affected-list wrapper matching UE 6 FRigInfluenceEntryModifier.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigInfluenceEntryModifier {
    pub affected_list: Vec<FRigElementKey>,
}

/// Per-event element influence graph matching UE 6 FRigInfluenceMap.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigInfluenceMap {
    pub event_name: String,
    pub entries: Vec<FRigInfluenceEntry>,
    key_to_index: BTreeMap<FRigElementKey, usize>,
}

impl FRigInfluenceMap {
    /// Construct an empty influence map for `event_name`.
    pub fn new(event_name: impl Into<String>) -> Self {
        Self {
            event_name: event_name.into(),
            entries: Vec::new(),
            key_to_index: BTreeMap::new(),
        }
    }

    /// Return the entry for `key`, creating one if absent.
    pub fn find_or_add(&mut self, key: FRigElementKey) -> &mut FRigInfluenceEntry {
        let idx = if let Some(&existing) = self.key_to_index.get(&key) {
            existing
        } else {
            let new_idx = self.entries.len();
            self.entries.push(FRigInfluenceEntry::new(key.clone()));
            self.key_to_index.insert(key, new_idx);
            new_idx
        };
        &mut self.entries[idx]
    }

    /// Borrow the entry for `key` if present.
    pub fn find(&self, key: &FRigElementKey) -> Option<&FRigInfluenceEntry> {
        self.key_to_index
            .get(key)
            .and_then(|&i| self.entries.get(i))
    }

    /// Remove the entry for `key` and rebuild the lookup index.
    pub fn remove(&mut self, key: &FRigElementKey) {
        if let Some(idx) = self.key_to_index.remove(key) {
            self.entries.remove(idx);
            self.rebuild_index();
        }
    }

    /// Invert source -> affected edges into affected -> source edges.
    pub fn inverse(&self) -> Self {
        let mut inverted = Self::new(self.event_name.clone());
        for entry in &self.entries {
            for affected in &entry.affected_list {
                inverted
                    .find_or_add(affected.clone())
                    .add_unique(entry.source.clone());
            }
        }
        inverted
    }

    /// Merge another influence map with matching event name into this map.
    pub fn merge(&mut self, other: &Self, ignore_event_name: bool) -> bool {
        if !ignore_event_name && !self.event_name.eq_ignore_ascii_case(&other.event_name) {
            return false;
        }
        for entry in &other.entries {
            let dst = self.find_or_add(entry.source.clone());
            dst.merge(entry);
        }
        true
    }

    /// Export a modifier copy for `key`.
    pub fn entry_modifier(&self, key: &FRigElementKey) -> FRigInfluenceEntryModifier {
        FRigInfluenceEntryModifier {
            affected_list: self
                .find(key)
                .map_or_else(Vec::new, |e| e.affected_list.clone()),
        }
    }

    /// Replace or remove the entry for `key` from a modifier.
    pub fn set_entry_modifier(
        &mut self,
        key: FRigElementKey,
        modifier: FRigInfluenceEntryModifier,
    ) {
        if modifier.affected_list.is_empty() {
            self.remove(&key);
        } else {
            self.find_or_add(key).affected_list = modifier.affected_list;
        }
    }

    /// Purge a deleted key from both sources and affected lists.
    pub fn on_key_removed(&mut self, key: &FRigElementKey) {
        self.remove(key);
        for entry in &mut self.entries {
            entry.on_key_removed(key);
        }
    }

    /// Rename all occurrences of `old_key` to `new_key`.
    pub fn on_key_renamed(&mut self, old_key: &FRigElementKey, new_key: &FRigElementKey) {
        for entry in &mut self.entries {
            entry.on_key_renamed(old_key, new_key);
        }
        self.rebuild_index();
    }

    /// Rebuild `key_to_index` from `entries`.
    fn rebuild_index(&mut self) {
        self.key_to_index.clear();
        for (idx, entry) in self.entries.iter().enumerate() {
            self.key_to_index.insert(entry.source.clone(), idx);
        }
    }
}

/// Collection of influence maps indexed by event name matching UE 6 FRigInfluenceMapPerEvent.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigInfluenceMapPerEvent {
    pub maps: Vec<FRigInfluenceMap>,
    event_to_index: BTreeMap<String, usize>,
}

impl FRigInfluenceMapPerEvent {
    /// Return the influence map for `event_name`, creating one if absent.
    pub fn find_or_add(&mut self, event_name: &str) -> &mut FRigInfluenceMap {
        let key = event_name.to_ascii_lowercase();
        let idx = if let Some(&existing) = self.event_to_index.get(&key) {
            existing
        } else {
            let new_idx = self.maps.len();
            self.maps.push(FRigInfluenceMap::new(event_name));
            self.event_to_index.insert(key, new_idx);
            new_idx
        };
        &mut self.maps[idx]
    }

    /// Borrow the influence map for `event_name` if present.
    pub fn find(&self, event_name: &str) -> Option<&FRigInfluenceMap> {
        self.event_to_index
            .get(&event_name.to_ascii_lowercase())
            .and_then(|&i| self.maps.get(i))
    }

    /// Invert every event influence map.
    pub fn inverse(&self) -> Self {
        let mut out = Self::default();
        for map in &self.maps {
            let idx = out.maps.len();
            out.event_to_index
                .insert(map.event_name.to_ascii_lowercase(), idx);
            out.maps.push(map.inverse());
        }
        out
    }

    /// Propagate a key removal across all event maps.
    pub fn on_key_removed(&mut self, key: &FRigElementKey) {
        for map in &mut self.maps {
            map.on_key_removed(key);
        }
    }

    /// Propagate a key rename across all event maps.
    pub fn on_key_renamed(&mut self, old_key: &FRigElementKey, new_key: &FRigElementKey) {
        for map in &mut self.maps {
            map.on_key_renamed(old_key, new_key);
        }
    }
}
