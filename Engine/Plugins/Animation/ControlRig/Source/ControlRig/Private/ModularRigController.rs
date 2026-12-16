use crate::control_rig_asset_reference::FControlRigAssetStrongReference;
use crate::control_rig_override::FControlRigOverrideValue;
use crate::modular_rig_model::{EModularRigNotification, FModularRigModel, FRigModuleReference};
use crate::rig_hierarchy_defines::FRigElementKey;
use crate::rig_name::FRigName;
use std::collections::BTreeSet;

/// Controller mutating FModularRigModel with validation and notifications matching UE 6 UModularRigController.
#[derive(Debug, Default, Clone)]
pub struct UModularRigController {
    pub suspend_notifications: bool,
    pub automatic_reparenting: bool,
    pub notifications: Vec<(EModularRigNotification, String)>,
}

impl UModularRigController {
    pub const MAX_NAME_LENGTH: usize = 100;

    /// Sanitize a module name by replacing invalid characters with underscores and truncating to MAX_NAME_LENGTH.
    pub fn sanitize_name(name: &mut FRigName, allow_namespaces: bool) {
        let mut out = String::with_capacity(name.len());
        for ch in name.as_str().chars() {
            if ch.is_ascii_alphanumeric() || ch == '_' || (allow_namespaces && ch == ':') {
                out.push(ch);
            } else {
                out.push('_');
            }
            if out.len() >= Self::MAX_NAME_LENGTH {
                break;
            }
        }
        name.set_name(out);
    }

    /// Return a sanitized copy of `name`.
    pub fn sanitized_name(name: &FRigName, allow_namespaces: bool) -> FRigName {
        let mut copy = name.clone();
        Self::sanitize_name(&mut copy, allow_namespaces);
        copy
    }

    /// Return true when `desired_name` is non-empty and not used by another module in `model`.
    pub fn is_name_available(
        model: &FModularRigModel,
        desired_name: &FRigName,
        skip_module: Option<&str>,
    ) -> bool {
        if desired_name.is_none() {
            return false;
        }
        !model.modules.iter().any(|m| {
            let skipped = skip_module.is_some_and(|s| m.name.eq_ignore_ascii_case(s));
            !skipped && m.name.eq_ignore_ascii_case(desired_name.as_str())
        })
    }

    /// Generate a unique sanitized module name in `model` starting from `desired_name`.
    pub fn safe_new_name(
        model: &FModularRigModel,
        desired_name: &FRigName,
        skip_module: Option<&str>,
    ) -> FRigName {
        let mut base = Self::sanitized_name(desired_name, false);
        if base.is_none() {
            base.set_name("Module");
        }
        if Self::is_name_available(model, &base, skip_module) {
            return base;
        }
        let prefix = base.as_str().to_string();
        let mut suffix = 1u32;
        loop {
            let candidate = FRigName::new(format!("{prefix}_{suffix}"));
            if Self::is_name_available(model, &candidate, skip_module) {
                return candidate;
            }
            suffix += 1;
        }
    }

    /// Add a new module from `asset_ref` under `parent_module_name` and return its assigned unique name.
    pub fn add_module_from_asset_reference(
        &mut self,
        model: &mut FModularRigModel,
        desired_name: &str,
        asset_ref: FControlRigAssetStrongReference,
        parent_module_name: &str,
    ) -> String {
        let unique = Self::safe_new_name(model, &FRigName::new(desired_name), None);
        let name = unique.as_str().to_string();
        let parent =
            if parent_module_name.is_empty() || model.find_module(parent_module_name).is_none() {
                String::new()
            } else {
                parent_module_name.to_string()
            };
        model
            .modules
            .push(FRigModuleReference::new(name.clone(), asset_ref, parent));
        model.update_cached_children();
        self.notify(EModularRigNotification::ModuleAdded, &name);
        name
    }

    /// Delete `module_name` and all of its child modules from `model`.
    pub fn delete_module(&mut self, model: &mut FModularRigModel, module_name: &str) -> bool {
        if model.find_module(module_name).is_none() {
            return false;
        }
        let mut to_remove = BTreeSet::new();
        to_remove.insert(module_name.to_ascii_lowercase());
        for m in &model.modules {
            if model.is_module_parented_to(&m.name, module_name) {
                to_remove.insert(m.name.to_ascii_lowercase());
            }
        }
        let mut kept = Vec::with_capacity(model.modules.len());
        for m in std::mem::take(&mut model.modules) {
            if to_remove.contains(&m.name.to_ascii_lowercase()) {
                model.deleted_modules.push(m);
            } else {
                kept.push(m);
            }
        }
        model.modules = kept;
        model.update_cached_children();
        self.notify(EModularRigNotification::ModuleRemoved, module_name);
        true
    }

    /// Rename `module_name` to a sanitized unique version of `new_name` and update children references.
    pub fn rename_module(
        &mut self,
        model: &mut FModularRigModel,
        module_name: &str,
        new_name: &str,
    ) -> Option<String> {
        let idx = model.find_module_index(module_name)?;
        let safe = Self::safe_new_name(model, &FRigName::new(new_name), Some(module_name));
        let final_name = safe.as_str().to_string();
        let old_name = model.modules[idx].name.clone();
        model.modules[idx].previous_name = old_name.clone();
        model.modules[idx].name = final_name.clone();
        for m in &mut model.modules {
            if m.parent_module_name.eq_ignore_ascii_case(&old_name) {
                m.parent_module_name = final_name.clone();
            }
        }
        model.update_cached_children();
        self.notify(EModularRigNotification::ModuleRenamed, &final_name);
        Some(final_name)
    }

    /// Reparent `module_name` beneath `new_parent_name`, rejecting cycles.
    pub fn reparent_module(
        &mut self,
        model: &mut FModularRigModel,
        module_name: &str,
        new_parent_name: &str,
    ) -> bool {
        if module_name.eq_ignore_ascii_case(new_parent_name) {
            return false;
        }
        if !new_parent_name.is_empty()
            && (model.find_module(new_parent_name).is_none()
                || model.is_module_parented_to(new_parent_name, module_name))
        {
            return false;
        }
        let Some(idx) = model.find_module_index(module_name) else {
            return false;
        };
        let old_parent = model.modules[idx].parent_module_name.clone();
        if old_parent.eq_ignore_ascii_case(new_parent_name) {
            return false;
        }
        model.modules[idx].previous_parent_name = old_parent;
        model.modules[idx].parent_module_name = new_parent_name.to_string();
        model.update_cached_children();
        self.notify(EModularRigNotification::ModuleReparented, module_name);
        true
    }

    /// Move `module_name` to `target_index` inside `model.modules`.
    pub fn reorder_module(
        &mut self,
        model: &mut FModularRigModel,
        module_name: &str,
        target_index: usize,
    ) -> bool {
        let Some(cur_idx) = model.find_module_index(module_name) else {
            return false;
        };
        let clamped = target_index.min(model.modules.len().saturating_sub(1));
        if cur_idx == clamped {
            return false;
        }
        let item = model.modules.remove(cur_idx);
        model.modules.insert(clamped, item);
        model.update_cached_children();
        self.notify(EModularRigNotification::ModuleReordered, module_name);
        true
    }

    /// Connect `connector_key` to `target_keys` in `model.connections`.
    pub fn connect_connector_to_elements(
        &mut self,
        model: &mut FModularRigModel,
        connector_key: FRigElementKey,
        target_keys: Vec<FRigElementKey>,
    ) -> bool {
        if !connector_key.is_valid() || target_keys.is_empty() {
            return false;
        }
        let name = connector_key.name.clone();
        model.connections.add_connection(connector_key, target_keys);
        self.notify(EModularRigNotification::ConnectionChanged, &name);
        true
    }

    /// Disconnect `connector_key` from `model.connections`.
    pub fn disconnect_connector(
        &mut self,
        model: &mut FModularRigModel,
        connector_key: &FRigElementKey,
    ) -> bool {
        if !model.connections.remove_connection(connector_key) {
            return false;
        }
        self.notify(
            EModularRigNotification::ConnectionChanged,
            &connector_key.name,
        );
        true
    }

    /// Apply a configuration override value onto `module_name`.
    pub fn set_config_value_in_module(
        &mut self,
        model: &mut FModularRigModel,
        module_name: &str,
        value: FControlRigOverrideValue,
    ) -> bool {
        let Some(module) = model.find_module_mut(module_name) else {
            return false;
        };
        if !module.config_overrides.add(value) {
            return false;
        }
        self.notify(
            EModularRigNotification::ModuleConfigValueChanged,
            module_name,
        );
        true
    }

    /// Bind an external variable on `module_name` to `source_path`.
    pub fn bind_module_variable(
        &mut self,
        model: &mut FModularRigModel,
        module_name: &str,
        variable_name: &str,
        source_path: &str,
    ) -> bool {
        let Some(module) = model.find_module_mut(module_name) else {
            return false;
        };
        module
            .bindings
            .insert(variable_name.to_string(), source_path.to_string());
        self.notify(
            EModularRigNotification::ModuleConfigValueChanged,
            module_name,
        );
        true
    }

    /// Select or deselect `module_name` inside `model.selected_module_names`.
    pub fn select_module(
        &mut self,
        model: &mut FModularRigModel,
        module_name: &str,
        selected: bool,
    ) -> bool {
        if model.find_module(module_name).is_none() {
            return false;
        }
        let existing = model
            .selected_module_names
            .iter()
            .position(|n| n.eq_ignore_ascii_case(module_name));
        match (selected, existing) {
            (true, None) => {
                model.selected_module_names.push(module_name.to_string());
                self.notify(EModularRigNotification::ModuleSelected, module_name);
                true
            }
            (false, Some(idx)) => {
                model.selected_module_names.remove(idx);
                self.notify(EModularRigNotification::ModuleDeselected, module_name);
                true
            }
            _ => false,
        }
    }

    /// Record a notification when notifications are not suspended.
    fn notify(&mut self, notification: EModularRigNotification, subject: &str) {
        if !self.suspend_notifications {
            self.notifications.push((notification, subject.to_string()));
        }
    }
}
