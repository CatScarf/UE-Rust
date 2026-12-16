use crate::rig_hierarchy_defines::persistent_name_hash;
use std::collections::BTreeMap;

/// Error reporting sink for string-to-override parsing matching UE 6 FControlRigOverrideValueErrorPipe.
#[derive(Debug, Default, Clone)]
pub struct FControlRigOverrideValueErrorPipe {
    pub num_errors: i32,
    pub messages: Vec<String>,
}

impl FControlRigOverrideValueErrorPipe {
    /// Record an error message and increment the error counter.
    pub fn report(&mut self, message: impl Into<String>) {
        self.num_errors += 1;
        self.messages.push(message.into());
    }

    /// Return the total number of recorded errors.
    pub fn num_errors(&self) -> i32 {
        self.num_errors
    }
}

/// Single property-path override value matching UE 6 FControlRigOverrideValue.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FControlRigOverrideValue {
    pub path: String,
    pub serialized_path: String,
    pub subject_key: String,
    pub owner_struct_name: String,
    pub value_as_string: String,
    pub data_bytes: Vec<u8>,
    pub hash: u32,
}

impl FControlRigOverrideValue {
    pub const PATH_SEPARATOR: &'static str = "->";
    pub const ARRAY_SEPARATOR: char = '[';

    /// Construct an override value from a path, owner struct name, string value, and optional subject key.
    pub fn new(
        path: impl Into<String>,
        owner_struct_name: impl Into<String>,
        value_as_string: impl Into<String>,
        subject_key: impl Into<String>,
    ) -> Self {
        let mut out = Self {
            path: path.into(),
            serialized_path: String::new(),
            subject_key: subject_key.into(),
            owner_struct_name: owner_struct_name.into(),
            value_as_string: value_as_string.into(),
            data_bytes: Vec::new(),
            hash: 0,
        };
        out.serialized_path = out.path.clone();
        out.migrate_deprecated_settings_path();
        out.recompute_hash();
        out
    }

    /// Return true when the path and owner struct are populated.
    pub fn is_valid(&self) -> bool {
        !self.path.is_empty() && !self.owner_struct_name.is_empty()
    }

    /// Clear all stored path, owner, value, and hash fields.
    pub fn reset(&mut self) {
        self.path.clear();
        self.serialized_path.clear();
        self.subject_key.clear();
        self.owner_struct_name.clear();
        self.value_as_string.clear();
        self.data_bytes.clear();
        self.hash = 0;
    }

    /// Replace the string representation and update the cached value hash.
    pub fn set_from_string(&mut self, value: impl Into<String>) {
        self.value_as_string = value.into();
        self.data_bytes = self.value_as_string.as_bytes().to_vec();
        self.recompute_hash();
    }

    /// Copy raw value bytes from another override when leaf layouts match.
    pub fn set_from_value(&mut self, other: &Self) -> bool {
        if !self.is_valid() || !other.is_valid() {
            return false;
        }
        self.value_as_string = other.value_as_string.clone();
        self.data_bytes = other.data_bytes.clone();
        self.recompute_hash();
        true
    }

    /// Split the `->`-delimited property path into individual segments.
    pub fn path_segments(&self) -> Vec<&str> {
        if self.path.is_empty() {
            Vec::new()
        } else {
            self.path.split(Self::PATH_SEPARATOR).collect()
        }
    }

    /// Remap pre-topology deprecated `FRigControlSettings` paths matching UE 6 MigrateDeprecatedSettingsPath.
    pub fn migrate_deprecated_settings_path(&mut self) {
        if self.owner_struct_name != "FRigControlElement" {
            return;
        }
        if self.path == "Settings->DisplayName" {
            self.path = "TopologyControlSettings->DisplayName".to_string();
        } else if self.path == "Settings->bShapeVisible" {
            self.path = "TopologyControlSettings->bShapeVisible".to_string();
        } else if self.path == "Settings->ShapeName" {
            self.path = "ShapeName".to_string();
            self.owner_struct_name = "FRigControlShapeData".to_string();
        } else if self.path == "Settings->ShapeColor" {
            self.path = "ShapeColor".to_string();
            self.owner_struct_name = "FRigControlShapeData".to_string();
        } else if let Some(rest) = self.path.strip_prefix("Settings->")
            && rest.starts_with("ShapeTransform")
        {
            self.path = rest.to_string();
            self.owner_struct_name = "FRigControlShapeData".to_string();
        }
    }

    /// Recompute the deterministic value hash over path, subject key, and serialized payload.
    pub fn recompute_hash(&mut self) {
        let mut h = persistent_name_hash(&self.path);
        h = h
            .wrapping_mul(31)
            .wrapping_add(persistent_name_hash(&self.subject_key));
        h = h
            .wrapping_mul(31)
            .wrapping_add(persistent_name_hash(&self.value_as_string));
        self.hash = h;
    }
}

/// Collection of indexed overrides keyed by `(subject_key, path)` matching UE 6 FControlRigOverrideContainer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FControlRigOverrideContainer {
    values: Vec<FControlRigOverrideValue>,
    uses_key_for_subject: bool,
    index_by_key: BTreeMap<(String, String), usize>,
}

impl Default for FControlRigOverrideContainer {
    /// Construct an empty override container keyed by subject and path.
    fn default() -> Self {
        Self {
            values: Vec::new(),
            uses_key_for_subject: true,
            index_by_key: BTreeMap::new(),
        }
    }
}

impl FControlRigOverrideContainer {
    /// Configure whether subject keys participate in override lookup.
    pub fn set_uses_key_for_subject(&mut self, uses_key: bool) {
        if self.uses_key_for_subject != uses_key {
            self.uses_key_for_subject = uses_key;
            self.rebuild_index();
        }
    }

    /// Return whether subject keys participate in override lookup.
    pub fn uses_key_for_subject(&self) -> bool {
        self.uses_key_for_subject
    }

    /// Clear all stored override entries and lookup indices.
    pub fn reset(&mut self) {
        self.values.clear();
        self.index_by_key.clear();
    }

    /// Return true when no overrides are stored.
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    /// Return the total number of stored overrides.
    pub fn num(&self) -> usize {
        self.values.len()
    }

    /// Borrow all stored override entries.
    pub fn values(&self) -> &[FControlRigOverrideValue] {
        &self.values
    }

    /// Insert or replace an override value in the container.
    pub fn add(&mut self, value: FControlRigOverrideValue) -> bool {
        if !value.is_valid() {
            return false;
        }
        let lookup = self.lookup_key(&value.subject_key, &value.path);
        if let Some(&idx) = self.index_by_key.get(&lookup) {
            self.values[idx] = value;
        } else {
            let idx = self.values.len();
            self.index_by_key.insert(lookup, idx);
            self.values.push(value);
        }
        true
    }

    /// Remove an override by path and optional subject key.
    pub fn remove(&mut self, path: &str, subject_key: &str) -> bool {
        let lookup = self.lookup_key(subject_key, path);
        let Some(idx) = self.index_by_key.remove(&lookup) else {
            return false;
        };
        self.values.remove(idx);
        self.rebuild_index();
        true
    }

    /// Remove every override whose path equals `path` or starts with `path->`.
    pub fn remove_matching_prefix(&mut self, path: &str, subject_key: &str) -> usize {
        let prefix = format!("{path}{}", FControlRigOverrideValue::PATH_SEPARATOR);
        let uses_key = self.uses_key_for_subject;
        let before = self.values.len();
        self.values.retain(|v| {
            let subject_match = !uses_key || v.subject_key.eq_ignore_ascii_case(subject_key);
            let path_match =
                v.path.eq_ignore_ascii_case(path) || v.path.starts_with(prefix.as_str());
            !(subject_match && path_match)
        });
        let removed = before - self.values.len();
        if removed > 0 {
            self.rebuild_index();
        }
        removed
    }

    /// Look up an override value by path and optional subject key.
    pub fn find(&self, path: &str, subject_key: &str) -> Option<&FControlRigOverrideValue> {
        let lookup = self.lookup_key(subject_key, path);
        self.index_by_key
            .get(&lookup)
            .and_then(|&idx| self.values.get(idx))
    }

    /// Return true when an override exists for `path` and `subject_key`.
    pub fn contains(&self, path: &str, subject_key: &str) -> bool {
        self.find(path, subject_key).is_some()
    }

    /// Compute a combined order-sensitive hash over all overrides in the container.
    pub fn hash_value(&self) -> u32 {
        let mut h = 0u32;
        for v in &self.values {
            h = h.wrapping_mul(31).wrapping_add(v.hash);
        }
        h
    }

    /// Build the canonical case-insensitive lookup key.
    fn lookup_key(&self, subject_key: &str, path: &str) -> (String, String) {
        let subj = if self.uses_key_for_subject {
            subject_key.to_ascii_lowercase()
        } else {
            String::new()
        };
        (subj, path.to_ascii_lowercase())
    }

    /// Rebuild the lookup map from the current `values` slice.
    fn rebuild_index(&mut self) {
        self.index_by_key.clear();
        for (idx, v) in self.values.iter().enumerate() {
            let key = self.lookup_key(&v.subject_key, &v.path);
            self.index_by_key.insert(key, idx);
        }
    }
}

/// Asset holding a reusable FControlRigOverrideContainer matching UE 6 UControlRigOverrideAsset.
#[derive(Debug, Default, Clone)]
pub struct UControlRigOverrideAsset {
    pub name: String,
    pub overrides: FControlRigOverrideContainer,
    pub change_counter: u64,
}

impl UControlRigOverrideAsset {
    /// Construct a named override asset.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            overrides: FControlRigOverrideContainer::default(),
            change_counter: 0,
        }
    }

    /// Increment the change counter to notify observers that override values changed.
    pub fn broadcast_changed(&mut self) {
        self.change_counter = self.change_counter.wrapping_add(1);
    }
}
