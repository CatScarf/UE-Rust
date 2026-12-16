use crate::control_rig_asset_reference::FControlRigAssetStrongReference;
use crate::modular_rig_model::FModularRigModel;
use crate::rig_hierarchy_cache::FCachedRigElement;
use crate::rig_hierarchy_defines::{FRigElementKey, FRigHierarchyModulePath, persistent_name_hash};
use crate::rig_module_defines::FModularRigSettings;
use std::collections::BTreeMap;

/// Lightweight handle identifying a module instance by name matching UE 6 FModuleInstanceHandle.
#[derive(Debug, Default, Clone, PartialEq, Eq, Hash)]
pub struct FModuleInstanceHandle {
    pub module_name: String,
}

impl FModuleInstanceHandle {
    /// Construct a module instance handle for `module_name`.
    pub fn new(module_name: impl Into<String>) -> Self {
        Self {
            module_name: module_name.into(),
        }
    }

    /// Return true when a non-empty module name is stored.
    pub fn is_valid(&self) -> bool {
        !self.module_name.is_empty()
    }
}

/// Live runtime instance of a single rig module matching UE 6 FRigModuleInstance.
#[derive(Debug, Default, Clone)]
pub struct FRigModuleInstance {
    pub name: String,
    pub rig_asset_reference: FControlRigAssetStrongReference,
    pub parent_module_name: String,
    pub cached_parent_index: Option<usize>,
    pub cached_child_indices: Vec<usize>,
    pub primary_connector: FCachedRigElement,
    pub construction_spawn_start_index: i32,
    pub post_construction_spawn_start_index: i32,
    pub supported_events: Vec<String>,
    pub variable_bindings: BTreeMap<String, String>,
}

impl FRigModuleInstance {
    /// Return true when this module has no parent module.
    pub fn is_root_module(&self) -> bool {
        self.parent_module_name.is_empty()
    }

    /// Return the `"<Name>:"` namespace prefix applied to elements spawned by this module.
    pub fn module_prefix(&self) -> String {
        format!(
            "{}{}",
            self.name,
            FRigHierarchyModulePath::MODULE_NAME_SUFFIX
        )
    }
}

/// Single queued module event execution entry matching UE 6 FRigModuleExecutionElement.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FRigModuleExecutionElement {
    pub module_name: String,
    pub event_name: String,
    pub executed: bool,
    pub duration_in_microseconds: f64,
}

impl FRigModuleExecutionElement {
    /// Compute a structural hash over module and event names matching UE 6 GetTypeHash.
    pub fn structure_hash(&self) -> u32 {
        persistent_name_hash(&self.module_name)
            .wrapping_mul(31)
            .wrapping_add(persistent_name_hash(&self.event_name))
    }
}

/// Recorded execution queue with wall-clock timing matching UE 6 FRigModuleExecutionQueue.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FRigModuleExecutionQueue {
    pub elements: Vec<FRigModuleExecutionElement>,
    pub total_duration_in_microseconds: f64,
}

impl FRigModuleExecutionQueue {
    /// Compute a shape-only hash (excluding durations) matching UE 6 GetTypeHash.
    pub fn shape_hash(&self) -> u32 {
        let mut h = 0u32;
        for elem in &self.elements {
            h = h.wrapping_mul(31).wrapping_add(elem.structure_hash());
        }
        h
    }
}

/// Runtime modular ControlRig orchestrating child module instances and event queues matching UE 6 UModularRig.
#[derive(Debug, Default, Clone)]
pub struct UModularRig {
    pub modules: Vec<FRigModuleInstance>,
    pub root_module_indices: Vec<usize>,
    pub supported_events: Vec<String>,
    pub modular_rig_settings: FModularRigSettings,
    pub execution_queue: Vec<FRigModuleExecutionElement>,
    pub execution_queue_front: usize,
    pub last_execution_queue: FRigModuleExecutionQueue,
    pub modular_rig_model: FModularRigModel,
}

impl UModularRig {
    /// Rebuild runtime module instances from `modular_rig_model`.
    pub fn initialize_from_model(&mut self) {
        self.modules.clear();
        self.root_module_indices.clear();
        for m in &self.modular_rig_model.modules {
            self.modules.push(FRigModuleInstance {
                name: m.name.clone(),
                rig_asset_reference: m.module_asset.clone(),
                parent_module_name: m.parent_module_name.clone(),
                cached_parent_index: None,
                cached_child_indices: Vec::new(),
                primary_connector: FCachedRigElement::default(),
                construction_spawn_start_index: -1,
                post_construction_spawn_start_index: -1,
                supported_events: vec!["ForwardsSolve".to_string()],
                variable_bindings: m.bindings.clone(),
            });
        }
        self.update_cached_children();
        self.update_supported_events();
    }

    /// Recompute cached parent/child index links across all live module instances.
    pub fn update_cached_children(&mut self) {
        self.root_module_indices.clear();
        for m in &mut self.modules {
            m.cached_parent_index = None;
            m.cached_child_indices.clear();
        }
        let parents: Vec<String> = self
            .modules
            .iter()
            .map(|m| m.parent_module_name.clone())
            .collect();
        for (idx, p_name) in parents.iter().enumerate() {
            if p_name.is_empty() {
                self.root_module_indices.push(idx);
            } else if let Some(p_idx) = self.find_module_index(p_name) {
                self.modules[idx].cached_parent_index = Some(p_idx);
                self.modules[p_idx].cached_child_indices.push(idx);
            } else {
                self.root_module_indices.push(idx);
            }
        }
    }

    /// Collect the deduplicated union of events supported by all child modules.
    pub fn update_supported_events(&mut self) {
        self.supported_events.clear();
        for m in &self.modules {
            for ev in &m.supported_events {
                if !self
                    .supported_events
                    .iter()
                    .any(|e| e.eq_ignore_ascii_case(ev))
                {
                    self.supported_events.push(ev.clone());
                }
            }
        }
    }

    /// Return the index of a module instance by case-insensitive name.
    pub fn find_module_index(&self, module_name: &str) -> Option<usize> {
        self.modules
            .iter()
            .position(|m| m.name.eq_ignore_ascii_case(module_name))
    }

    /// Borrow a module instance by name.
    pub fn find_module(&self, module_name: &str) -> Option<&FRigModuleInstance> {
        self.find_module_index(module_name)
            .and_then(|i| self.modules.get(i))
    }

    /// Locate the module instance owning `element_key` via its namespace prefix.
    pub fn find_module_for_element(
        &self,
        element_key: &FRigElementKey,
    ) -> Option<&FRigModuleInstance> {
        let ns = element_key
            .name
            .split_once(FRigHierarchyModulePath::MODULE_NAME_SUFFIX)
            .map(|(prefix, _)| prefix)?;
        self.find_module(ns)
    }

    /// Return all module names in depth-first hierarchical order.
    pub fn module_names(&self) -> Vec<String> {
        let mut names = Vec::with_capacity(self.modules.len());
        let mut stack: Vec<usize> = self.root_module_indices.iter().rev().copied().collect();
        while let Some(idx) = stack.pop() {
            if let Some(m) = self.modules.get(idx) {
                names.push(m.name.clone());
                for &child in m.cached_child_indices.iter().rev() {
                    stack.push(child);
                }
            }
        }
        names
    }

    /// Return true when `module_name` has `descendant_name` as a direct or indirect child.
    pub fn has_child_module(
        &self,
        module_name: &str,
        descendant_name: &str,
        recursive: bool,
    ) -> bool {
        let Some(root_idx) = self.find_module_index(module_name) else {
            return false;
        };
        let mut stack = self.modules[root_idx].cached_child_indices.clone();
        while let Some(idx) = stack.pop() {
            let Some(m) = self.modules.get(idx) else {
                continue;
            };
            if m.name.eq_ignore_ascii_case(descendant_name) {
                return true;
            }
            if recursive {
                stack.extend_from_slice(&m.cached_child_indices);
            }
        }
        false
    }

    /// Return a handle to `module_name` if it exists in this rig.
    pub fn handle(&self, module_name: &str) -> FModuleInstanceHandle {
        if self.find_module(module_name).is_some() {
            FModuleInstanceHandle::new(module_name)
        } else {
            FModuleInstanceHandle::default()
        }
    }

    /// Enqueue `event_name` across all modules that support it in depth-first order and execute the queue.
    pub fn execute_event_on_all_modules(&mut self, event_name: &str) -> Vec<String> {
        let ordered = self.module_names();
        self.execution_queue.clear();
        self.execution_queue_front = 0;
        let mut executed_modules = Vec::new();
        for name in ordered {
            let supports = self.find_module(&name).is_some_and(|m| {
                m.supported_events
                    .iter()
                    .any(|e| e.eq_ignore_ascii_case(event_name))
            });
            if supports {
                self.execution_queue.push(FRigModuleExecutionElement {
                    module_name: name.clone(),
                    event_name: event_name.to_string(),
                    executed: false,
                    duration_in_microseconds: 0.0,
                });
                executed_modules.push(name);
            }
        }
        self.execute_queue();
        executed_modules
    }

    /// Advance and execute every pending item in `execution_queue`.
    pub fn execute_queue(&mut self) {
        while self.execution_queue_front < self.execution_queue.len() {
            let idx = self.execution_queue_front;
            self.execution_queue[idx].executed = true;
            self.execution_queue_front += 1;
        }
        self.last_execution_queue = FRigModuleExecutionQueue {
            elements: self.execution_queue.clone(),
            total_duration_in_microseconds: self
                .execution_queue
                .iter()
                .map(|e| e.duration_in_microseconds)
                .sum(),
        };
    }

    /// Clear the active execution queue and rewind its cursor.
    pub fn reset_execution_queue(&mut self) {
        self.execution_queue.clear();
        self.execution_queue_front = 0;
    }
}
