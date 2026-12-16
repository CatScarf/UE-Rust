use crate::rig_vm_debug_info::FRigVMDebugInfo;
use crate::rig_vm_graph_function_definition::FRigVMGraphFunctionHeader;
use crate::rig_vm_graph_function_host::{FRigVMGraphFunctionStore, IRigVMGraphFunctionHost};
use crate::rig_vm_host::{FRigVMRuntimeSettings, FRigVMUserDefinedTypesInfo, URigVMHost};
use crate::rig_vm_property_bag::{EPropertyBagAlterationResult, FRigVMPropertyBag};
use crate::rig_vm_variable_description::{
    FRigVMGraphVariableDescription, FRigVMPropertyDescription,
    property_description_from_variable_description,
};
use crate::rig_vm_variant::{FRigVMGuid, FRigVMVariant};
use std::collections::BTreeMap;

/// Compilation and cleanliness status matching UE 6 ERigVMAssetStatus.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum ERigVMAssetStatus {
    #[default]
    Unknown = 0,
    Dirty = 1,
    Error = 2,
    UpToDate = 3,
    BeingCreated = 4,
    UpToDateWithWarnings = 5,
}

/// Blueprint-independent RigVM runtime asset matching UE 6 URigVMRuntimeAsset.
#[derive(Debug, Default, Clone)]
pub struct URigVMRuntimeAsset {
    pub asset_name: String,
    pub runtime_settings: FRigVMRuntimeSettings,
    pub asset_variant: FRigVMVariant,
    pub user_defined_types: FRigVMUserDefinedTypesInfo,
    pub variables: FRigVMPropertyBag,
    pub variable_descriptions: Vec<FRigVMGraphVariableDescription>,
    pub graph_function_store: FRigVMGraphFunctionStore,
    pub public_graph_functions: Vec<FRigVMGraphFunctionHeader>,
    pub supported_event_names: Vec<String>,
    pub required_plugins: Vec<String>,
    pub status: ERigVMAssetStatus,
    pub debug_info: FRigVMDebugInfo,
    archetype_instance_ids: Vec<u64>,
}

impl IRigVMGraphFunctionHost for URigVMRuntimeAsset {
    /// Return the asset's hosted graph function store.
    fn get_rig_vm_graph_function_store(&self) -> &FRigVMGraphFunctionStore {
        &self.graph_function_store
    }

    /// Mutably return the asset's hosted graph function store.
    fn get_rig_vm_graph_function_store_mut(&mut self) -> &mut FRigVMGraphFunctionStore {
        &mut self.graph_function_store
    }
}

impl URigVMRuntimeAsset {
    /// Construct a new RigVM runtime asset with a deterministic variant GUID.
    pub fn new(asset_name: impl Into<String>) -> Self {
        let name = asset_name.into();
        let guid = FRigVMVariant::generate_guid(&name);
        Self {
            asset_name: name,
            asset_variant: FRigVMVariant {
                guid,
                tags: Vec::new(),
            },
            status: ERigVMAssetStatus::UpToDate,
            ..Self::default()
        }
    }

    /// Return true when the asset is UpToDate or UpToDateWithWarnings.
    pub const fn is_up_to_date(&self) -> bool {
        matches!(
            self.status,
            ERigVMAssetStatus::UpToDate | ERigVMAssetStatus::UpToDateWithWarnings
        )
    }

    /// Mark the asset dirty after a structural edit unless skipped.
    pub fn mark_asset_as_structurally_modified(&mut self, skip_dirty_status: bool) {
        if !skip_dirty_status {
            self.status = ERigVMAssetStatus::Dirty;
        }
    }

    /// Add a graph variable description and sync it into the runtime property bag.
    pub fn add_member_variable(&mut self, desc: FRigVMGraphVariableDescription) -> bool {
        if self.get_variable_index(&desc.name).is_some() {
            return false;
        }
        let prop = property_description_from_variable_description(&desc, false);
        self.variables.add_properties(&[prop]);
        self.variable_descriptions.push(desc);
        self.status = ERigVMAssetStatus::Dirty;
        true
    }

    /// Find the index of a member variable by name.
    pub fn get_variable_index(&self, name: &str) -> Option<usize> {
        self.variable_descriptions
            .iter()
            .position(|v| v.name == name)
    }

    /// Find the index of a member variable by GUID.
    pub fn get_variable_index_by_guid(&self, guid: FRigVMGuid) -> Option<usize> {
        self.variable_descriptions
            .iter()
            .position(|v| v.guid == guid)
    }

    /// Remove a member variable by name from both metadata and the property bag.
    pub fn remove_member_variable(&mut self, name: &str) -> bool {
        let Some(idx) = self.get_variable_index(name) else {
            return false;
        };
        self.variable_descriptions.remove(idx);
        let removed =
            self.variables.remove_property_by_name(name) == EPropertyBagAlterationResult::Success;
        self.status = ERigVMAssetStatus::Dirty;
        removed
    }

    /// Rename a member variable while preserving its value and slot order.
    pub fn rename_member_variable(&mut self, old_name: &str, new_name: &str) -> bool {
        if old_name == new_name
            || new_name.is_empty()
            || self.get_variable_index(new_name).is_some()
        {
            return false;
        }
        let Some(idx) = self.get_variable_index(old_name) else {
            return false;
        };
        let old_text = self
            .variables
            .get_property_index_by_name(old_name)
            .map(|p| self.variables.get_data_as_string(p))
            .unwrap_or_default();
        self.variable_descriptions[idx].name = new_name.to_string();
        self.variables.remove_property_by_name(old_name);
        let mut prop =
            property_description_from_variable_description(&self.variable_descriptions[idx], false);
        prop.default_value = old_text;
        self.variables.add_properties(&[prop]);
        self.status = ERigVMAssetStatus::Dirty;
        true
    }

    /// Move a member variable to a new display order index.
    pub fn set_variable_index(&mut self, name: &str, new_index: usize) -> bool {
        let Some(old_index) = self.get_variable_index(name) else {
            return false;
        };
        if new_index >= self.variable_descriptions.len() || old_index == new_index {
            return false;
        }
        let item = self.variable_descriptions.remove(old_index);
        self.variable_descriptions.insert(new_index, item);
        true
    }

    /// Update a member variable's default value in place without marking structural changes.
    pub fn set_variable_default_value(&mut self, name: &str, default_value: &str) -> bool {
        let Some(idx) = self.get_variable_index(name) else {
            return false;
        };
        self.variable_descriptions[idx].default_value = default_value.to_string();
        if let Some(bag_idx) = self.variables.get_property_index_by_name(name) {
            return self.variables.set_data_from_string(bag_idx, default_value);
        }
        false
    }

    /// Instantiate a configured URigVMHost carrying this asset's variables and supported events.
    pub fn instantiate_host(&mut self, instance_id: u64) -> URigVMHost {
        let mut host = URigVMHost::new(self.asset_name.clone());
        host.is_blueprint_independent = true;
        host.vm_runtime_settings = self.runtime_settings.clone();
        host.supported_events = self.supported_event_names.clone();
        let descs: Vec<FRigVMPropertyDescription> = self
            .variable_descriptions
            .iter()
            .map(|v| property_description_from_variable_description(v, false))
            .collect();
        host.add_variables(&descs);
        if !self.archetype_instance_ids.contains(&instance_id) {
            self.archetype_instance_ids.push(instance_id);
        }
        host
    }

    /// Unregister an active archetype instance id.
    pub fn remove_instance(&mut self, instance_id: u64) {
        self.archetype_instance_ids.retain(|&id| id != instance_id);
    }

    /// Return the active archetype instance identifiers.
    pub fn archetype_instances(&self) -> &[u64] {
        &self.archetype_instance_ids
    }

    /// Refresh the cached public graph function headers from the graph function store.
    pub fn sync_public_graph_functions(&mut self) {
        self.public_graph_functions = self
            .graph_function_store
            .public_functions
            .iter()
            .map(|f| f.header.clone())
            .collect();
    }

    /// Build a deterministic map of variable default values keyed by name.
    pub fn export_variable_defaults(&self) -> BTreeMap<String, String> {
        self.variable_descriptions
            .iter()
            .map(|v| (v.name.clone(), v.default_value.clone()))
            .collect()
    }
}
