use crate::control_rig_asset_reference::{
    FControlRigAssetSoftReference, FControlRigAssetStrongReference,
};
use crate::control_rig_override::FControlRigOverrideContainer;
use crate::rig_hierarchy_defines::{FRigElementKey, FRigHierarchyModulePath};
use std::collections::BTreeMap;

/// Change notification kind broadcast by UModularRigController matching UE 6 EModularRigNotification.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EModularRigNotification {
    ModuleAdded = 0,
    ModuleRenamed = 1,
    ModuleRemoved = 2,
    ModuleReparented = 3,
    ModuleReordered = 4,
    ConnectionChanged = 5,
    ModuleConfigValueChanged = 6,
    ModuleShortNameChanged = 7,
    InteractionBracketOpened = 8,
    InteractionBracketClosed = 9,
    InteractionBracketCanceled = 10,
    ModuleClassChanged = 11,
    ModuleSelected = 12,
    ModuleDeselected = 13,
    #[default]
    Max = 14,
}

/// Authored module entry within FModularRigModel matching UE 6 FRigModuleReference.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigModuleReference {
    pub name: String,
    pub parent_module_name: String,
    pub previous_name: String,
    pub previous_parent_name: String,
    pub module_asset: FControlRigAssetStrongReference,
    pub module_asset_path: String,
    pub config_overrides: FControlRigOverrideContainer,
    pub bindings: BTreeMap<String, String>,
    pub cached_child_indices: Vec<usize>,
}

impl FRigModuleReference {
    /// Construct a module reference with `config_overrides` set to non-keyed subject mode.
    pub fn new(
        name: impl Into<String>,
        module_asset: FControlRigAssetStrongReference,
        parent_module_name: impl Into<String>,
    ) -> Self {
        let mut config_overrides = FControlRigOverrideContainer::default();
        config_overrides.set_uses_key_for_subject(false);
        let module_asset_path = module_asset.path_name().to_string();
        Self {
            name: name.into(),
            parent_module_name: parent_module_name.into(),
            previous_name: String::new(),
            previous_parent_name: String::new(),
            module_asset,
            module_asset_path,
            config_overrides,
            bindings: BTreeMap::new(),
            cached_child_indices: Vec::new(),
        }
    }

    /// Return the namespace prefix `"<Name>:"` prepended to this module's elements.
    pub fn element_prefix(&self) -> String {
        format!(
            "{}{}",
            self.name,
            FRigHierarchyModulePath::MODULE_NAME_SUFFIX
        )
    }

    /// Return true when this module is nested under a parent module.
    pub fn has_parent_module(&self) -> bool {
        !self.parent_module_name.is_empty()
    }

    /// Return true when this module sits at the root of the modular rig.
    pub fn is_root_module(&self) -> bool {
        !self.has_parent_module()
    }

    /// Update the referenced module asset and synchronize its stored path.
    pub fn set_module_asset(&mut self, asset: FControlRigAssetStrongReference) {
        self.module_asset_path = asset.path_name().to_string();
        self.module_asset = asset;
    }

    /// Return the active module asset path, falling back to `module_asset_path`.
    pub fn resolved_asset_path(&self) -> &str {
        if self.module_asset.is_valid() {
            self.module_asset.path_name()
        } else {
            &self.module_asset_path
        }
    }
}

/// Single connector-to-targets mapping matching UE 6 FModularRigSingleConnection.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FModularRigSingleConnection {
    pub connector: FRigElementKey,
    pub targets: Vec<FRigElementKey>,
}

impl FModularRigSingleConnection {
    /// Construct a single-target connection entry.
    pub fn single(connector: FRigElementKey, target: FRigElementKey) -> Self {
        Self {
            connector,
            targets: vec![target],
        }
    }

    /// Construct a multi-target array connector entry.
    pub fn multi(connector: FRigElementKey, targets: Vec<FRigElementKey>) -> Self {
        Self { connector, targets }
    }
}

/// Ordered connection table with reverse lookup map matching UE 6 FModularRigConnections.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FModularRigConnections {
    connection_list: Vec<FModularRigSingleConnection>,
    reverse_connection_map: BTreeMap<FRigElementKey, Vec<FRigElementKey>>,
}

impl FModularRigConnections {
    /// Borrow all connections in creation order.
    pub fn connection_list(&self) -> &[FModularRigSingleConnection] {
        &self.connection_list
    }

    /// Return true when no connections are registered.
    pub fn is_empty(&self) -> bool {
        self.connection_list.is_empty()
    }

    /// Return the total number of registered connections.
    pub fn num(&self) -> usize {
        self.connection_list.len()
    }

    /// Rebuild the reverse target-to-connectors map from `connection_list`.
    pub fn update_from_connection_list(&mut self) {
        self.reverse_connection_map.clear();
        for conn in &self.connection_list {
            for target in &conn.targets {
                let entry = self
                    .reverse_connection_map
                    .entry(target.clone())
                    .or_default();
                if !entry.contains(&conn.connector) {
                    entry.push(conn.connector.clone());
                }
            }
        }
    }

    /// Add or replace the targets connected to `connector`.
    pub fn add_connection(&mut self, connector: FRigElementKey, targets: Vec<FRigElementKey>) {
        self.remove_connection(&connector);
        for target in &targets {
            let entry = self
                .reverse_connection_map
                .entry(target.clone())
                .or_default();
            if !entry.contains(&connector) {
                entry.push(connector.clone());
            }
        }
        self.connection_list
            .push(FModularRigSingleConnection::multi(connector, targets));
    }

    /// Remove any connection owned by `connector`.
    pub fn remove_connection(&mut self, connector: &FRigElementKey) -> bool {
        let Some(idx) = self.find_connection_index(connector) else {
            return false;
        };
        let removed = self.connection_list.remove(idx);
        for target in &removed.targets {
            if let Some(list) = self.reverse_connection_map.get_mut(target) {
                list.retain(|k| k != connector);
                if list.is_empty() {
                    self.reverse_connection_map.remove(target);
                }
            }
        }
        true
    }

    /// Locate the connection index for `connector_key`.
    pub fn find_connection_index(&self, connector_key: &FRigElementKey) -> Option<usize> {
        self.connection_list
            .iter()
            .position(|c| &c.connector == connector_key)
    }

    /// Return the primary target connected to `connector_key`, if any.
    pub fn find_target_from_connector(
        &self,
        connector_key: &FRigElementKey,
    ) -> Option<&FRigElementKey> {
        let idx = self.find_connection_index(connector_key)?;
        self.connection_list[idx].targets.first()
    }

    /// Return all targets connected to `connector_key`.
    pub fn find_targets_from_connector(&self, connector_key: &FRigElementKey) -> &[FRigElementKey] {
        match self.find_connection_index(connector_key) {
            Some(idx) => &self.connection_list[idx].targets,
            None => &[],
        }
    }

    /// Return all connectors currently pointing at `target_key`.
    pub fn find_connectors_from_target(&self, target_key: &FRigElementKey) -> &[FRigElementKey] {
        self.reverse_connection_map
            .get(target_key)
            .map_or(&[], Vec::as_slice)
    }

    /// Return true when `connector_key` has a registered connection.
    pub fn has_connection(&self, connector_key: &FRigElementKey) -> bool {
        self.find_connection_index(connector_key).is_some()
    }

    /// Build a strip-namespaced connector-to-targets map for a single `module_name`.
    pub fn module_connection_map(
        &self,
        module_name: &str,
    ) -> BTreeMap<FRigElementKey, Vec<FRigElementKey>> {
        let prefix = format!(
            "{module_name}{}",
            FRigHierarchyModulePath::MODULE_NAME_SUFFIX
        );
        let mut map = BTreeMap::new();
        for conn in &self.connection_list {
            if let Some(stripped) = conn.connector.name.strip_prefix(&prefix) {
                let local_key = FRigElementKey::new(stripped, conn.connector.element_type);
                map.insert(local_key, conn.targets.clone());
            }
        }
        map
    }
}

/// Complete authored modular rig graph matching UE 6 FModularRigModel.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FModularRigModel {
    pub modules: Vec<FRigModuleReference>,
    pub root_module_indices: Vec<usize>,
    pub deleted_modules: Vec<FRigModuleReference>,
    pub connections: FModularRigConnections,
    pub previous_module_paths: BTreeMap<String, String>,
    pub selected_module_names: Vec<String>,
}

impl FModularRigModel {
    /// Rebuild `root_module_indices` and every module's `cached_child_indices`.
    pub fn update_cached_children(&mut self) {
        self.root_module_indices.clear();
        for m in &mut self.modules {
            m.cached_child_indices.clear();
        }
        let parent_names: Vec<String> = self
            .modules
            .iter()
            .map(|m| m.parent_module_name.clone())
            .collect();
        for (idx, parent_name) in parent_names.iter().enumerate() {
            if parent_name.is_empty() {
                self.root_module_indices.push(idx);
            } else if let Some(parent_idx) = self.find_module_index(parent_name) {
                self.modules[parent_idx].cached_child_indices.push(idx);
            } else {
                self.root_module_indices.push(idx);
            }
        }
    }

    /// Find the index of a module by case-insensitive name.
    pub fn find_module_index(&self, module_name: &str) -> Option<usize> {
        self.modules
            .iter()
            .position(|m| m.name.eq_ignore_ascii_case(module_name))
    }

    /// Borrow a module reference by name.
    pub fn find_module(&self, module_name: &str) -> Option<&FRigModuleReference> {
        self.find_module_index(module_name)
            .and_then(|i| self.modules.get(i))
    }

    /// Mutably borrow a module reference by name.
    pub fn find_module_mut(&mut self, module_name: &str) -> Option<&mut FRigModuleReference> {
        self.find_module_index(module_name)
            .and_then(|i| self.modules.get_mut(i))
    }

    /// Resolve a hierarchical module path (e.g. `"Root/Arm"`) into a module reference.
    pub fn find_module_by_path(&self, module_path: &str) -> Option<&FRigModuleReference> {
        if let Some(mapped) = self.previous_module_paths.get(module_path)
            && let Some(found) = self.find_module(mapped)
        {
            return Some(found);
        }
        let leaf = module_path.rsplit('/').next().unwrap_or(module_path);
        self.find_module(leaf)
    }

    /// Return true when `child_name` is a direct or indirect descendant of `parent_name`.
    pub fn is_module_parented_to(&self, child_name: &str, parent_name: &str) -> bool {
        let mut cursor = self.find_module(child_name);
        let mut guard = 0usize;
        while let Some(m) = cursor {
            if m.parent_module_name.eq_ignore_ascii_case(parent_name) {
                return true;
            }
            if m.parent_module_name.is_empty() || guard > self.modules.len() {
                break;
            }
            guard += 1;
            cursor = self.find_module(&m.parent_module_name);
        }
        false
    }

    /// Collect all module names in depth-first hierarchical traversal order.
    pub fn depth_first_module_names(&self) -> Vec<String> {
        let mut out = Vec::with_capacity(self.modules.len());
        let mut stack: Vec<usize> = self.root_module_indices.iter().rev().copied().collect();
        while let Some(idx) = stack.pop() {
            if let Some(m) = self.modules.get(idx) {
                out.push(m.name.clone());
                for &child in m.cached_child_indices.iter().rev() {
                    stack.push(child);
                }
            }
        }
        out
    }

    /// Sort `names` according to depth-first module order in the model.
    pub fn sort_module_names(&self, names: &[String]) -> Vec<String> {
        let order = self.depth_first_module_names();
        let mut out = Vec::with_capacity(names.len());
        for name in &order {
            if names.iter().any(|n| n.eq_ignore_ascii_case(name)) {
                out.push(name.clone());
            }
        }
        out
    }

    /// Find all module instances whose resolved source matches `source`.
    pub fn find_module_instances_of_source(
        &self,
        source: &FControlRigAssetSoftReference,
    ) -> Vec<&FRigModuleReference> {
        let target_path = source.path_name();
        self.modules
            .iter()
            .filter(|m| m.resolved_asset_path() == target_path)
            .collect()
    }
}

/// Clipboard payload for a single module's settings matching UE 6 FModularRigModuleSettingsForClipboard.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FModularRigModuleSettingsForClipboard {
    pub module_class: String,
    pub defaults: BTreeMap<String, String>,
    pub overrides: BTreeMap<String, String>,
    pub bindings: BTreeMap<String, String>,
}

/// Clipboard container mapping module names to exported settings matching UE 6 FModularRigModuleSettingsSetForClipboard.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FModularRigModuleSettingsSetForClipboard {
    pub settings: BTreeMap<String, FModularRigModuleSettingsForClipboard>,
}
