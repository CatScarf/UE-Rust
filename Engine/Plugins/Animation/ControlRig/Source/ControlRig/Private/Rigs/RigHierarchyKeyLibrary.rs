use crate::rig_hierarchy_defines::{FRigComponentKey, FRigElementKey, FRigHierarchyKey};

/// Blueprint/script helper library for FRigHierarchyKey matching UE 6 URigHierarchyKeyLibrary.
pub struct URigHierarchyKeyLibrary;

impl URigHierarchyKeyLibrary {
    /// Return true if `key` addresses an element rather than a component.
    pub fn is_hierarchy_key_element(key: &FRigHierarchyKey) -> bool {
        matches!(key, FRigHierarchyKey::Element(_))
    }

    /// Return true if `key` addresses a component rather than an element.
    pub fn is_hierarchy_key_component(key: &FRigHierarchyKey) -> bool {
        matches!(key, FRigHierarchyKey::Component(_))
    }

    /// Extract the element key (or owning element key for a component), or invalid key if unset.
    pub fn element_key_from_hierarchy_key(key: &FRigHierarchyKey) -> FRigElementKey {
        match key {
            FRigHierarchyKey::Element(e) => e.clone(),
            FRigHierarchyKey::Component(c) => c.element_key.clone(),
            FRigHierarchyKey::Invalid => FRigElementKey::default(),
        }
    }

    /// Extract the component key, or invalid key unless `key` addresses a component.
    pub fn component_key_from_hierarchy_key(key: &FRigHierarchyKey) -> FRigComponentKey {
        match key {
            FRigHierarchyKey::Component(c) => c.clone(),
            FRigHierarchyKey::Element(_) | FRigHierarchyKey::Invalid => FRigComponentKey::default(),
        }
    }

    /// Wrap an element key inside a hierarchy key.
    pub fn make_hierarchy_key_from_element_key(key: FRigElementKey) -> FRigHierarchyKey {
        FRigHierarchyKey::from_element(key)
    }

    /// Wrap a component key inside a hierarchy key.
    pub fn make_hierarchy_key_from_component_key(key: FRigComponentKey) -> FRigHierarchyKey {
        FRigHierarchyKey::from_component(key)
    }
}
