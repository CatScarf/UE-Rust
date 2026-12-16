use crate::rig_hierarchy_defines::{FRigComponentKey, FRigElementKey, FRigHierarchyKey};

/// Serialized component state snapshot matching UE 6 FRigComponentState.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigComponentState {
    pub component_struct_name: String,
    pub data: Vec<u8>,
}

impl FRigComponentState {
    /// Return true when a valid component struct name is recorded.
    pub fn is_valid(&self) -> bool {
        !self.component_struct_name.is_empty()
    }
}

/// Topology-side descriptor for a component attached to an element matching UE 6 FRigBaseComponentTopologyData.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FRigBaseComponentTopologyData {
    pub key: FRigComponentKey,
    pub struct_hash: u32,
    pub index_in_hierarchy: i32,
    pub index_in_element: i32,
    pub created_at_instruction_index: i32,
    pub spawn_index: i32,
}

impl Default for FRigBaseComponentTopologyData {
    /// Construct an unassigned component topology descriptor.
    fn default() -> Self {
        Self {
            key: FRigComponentKey::default(),
            struct_hash: 0,
            index_in_hierarchy: -1,
            index_in_element: -1,
            created_at_instruction_index: -1,
            spawn_index: -1,
        }
    }
}

impl FRigBaseComponentTopologyData {
    /// Return true when this component has a valid key and hierarchy slot.
    pub fn is_valid(&self) -> bool {
        self.key.is_valid() && self.index_in_hierarchy >= 0
    }
}

/// Base component attached to a rig element or top-level hierarchy matching UE 6 FRigBaseComponent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FRigBaseComponent {
    pub key: FRigComponentKey,
    pub struct_name: String,
    pub index_in_hierarchy: i32,
    pub index_in_element: i32,
    pub created_at_instruction_index: i32,
    pub spawn_index: i32,
    pub selected: bool,
    pub payload: Vec<u8>,
}

impl Default for FRigBaseComponent {
    /// Construct a default unattached rig component.
    fn default() -> Self {
        Self {
            key: FRigComponentKey::default(),
            struct_name: "RigBaseComponent".to_string(),
            index_in_hierarchy: -1,
            index_in_element: -1,
            created_at_instruction_index: -1,
            spawn_index: -1,
            selected: false,
            payload: Vec::new(),
        }
    }
}

impl FRigBaseComponent {
    /// Construct a named component attached to an element key.
    pub fn new(
        element_key: FRigElementKey,
        name: impl Into<String>,
        struct_name: impl Into<String>,
    ) -> Self {
        Self {
            key: FRigComponentKey::new(element_key, name),
            struct_name: struct_name.into(),
            ..Self::default()
        }
    }

    /// Return the default component name derived from its struct name.
    pub fn default_component_name(&self) -> &str {
        if self.struct_name.is_empty() {
            "Component"
        } else {
            &self.struct_name
        }
    }

    /// Return true when this component was spawned procedurally during construction.
    pub fn is_procedural(&self) -> bool {
        self.created_at_instruction_index >= 0
    }

    /// Return true when this component is not attached to any specific element.
    pub fn is_top_level(&self) -> bool {
        !self.key.element_key.is_valid()
    }

    /// Capture the component state snapshot matching FRigBaseComponent::GetState.
    pub fn state(&self) -> FRigComponentState {
        FRigComponentState {
            component_struct_name: self.struct_name.clone(),
            data: self.payload.clone(),
        }
    }

    /// Restore state if the struct name matches matching FRigBaseComponent::SetState.
    pub fn set_state(&mut self, state: &FRigComponentState) -> bool {
        if !state.is_valid() || state.component_struct_name != self.struct_name {
            return false;
        }
        self.payload = state.data.clone();
        true
    }

    /// Update component key when an element or component is renamed.
    pub fn on_rig_hierarchy_key_changed(
        &mut self,
        old_key: &FRigHierarchyKey,
        new_key: &FRigHierarchyKey,
    ) {
        if let (FRigHierarchyKey::Element(old_e), FRigHierarchyKey::Element(new_e)) =
            (old_key, new_key)
            && &self.key.element_key == old_e
        {
            self.key.element_key = new_e.clone();
        }
    }
}
