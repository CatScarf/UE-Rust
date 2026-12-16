use crate::navigation_system_types::FNavBox;
use std::collections::BTreeMap;

/// Registered navigation element descriptor matching UE 6 FNavigationElement.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FNavigationElement {
    pub handle: u64,
    pub name: String,
    pub bounds: FNavBox,
    pub has_geometry: bool,
    pub has_modifiers: bool,
}

/// World-level registry tracking registered navigation elements and custom link components matching UE 6 UNavigationObjectRepository.
#[derive(Debug, Default, Clone)]
pub struct UNavigationObjectRepository {
    pub elements: BTreeMap<u64, FNavigationElement>,
    pub custom_link_ids: BTreeMap<u64, u64>,
    pub next_handle: u64,
}

impl UNavigationObjectRepository {
    /// Register or update a navigation element and return its assigned handle.
    pub fn add_navigation_element(&mut self, mut element: FNavigationElement) -> u64 {
        if element.handle == 0 {
            self.next_handle += 1;
            element.handle = self.next_handle;
        }
        let h = element.handle;
        self.elements.insert(h, element);
        h
    }

    /// Remove the navigation element associated with `handle`.
    pub fn remove_navigation_element(&mut self, handle: u64) -> Option<FNavigationElement> {
        self.elements.remove(&handle)
    }

    /// Look up a navigation element by `handle`.
    pub fn get_navigation_element(&self, handle: u64) -> Option<&FNavigationElement> {
        self.elements.get(&handle)
    }

    /// Register a custom navigation link owner mapping `(link_id -> owner_handle)`.
    pub fn register_custom_link(&mut self, link_id: u64, owner_handle: u64) {
        self.custom_link_ids.insert(link_id, owner_handle);
    }

    /// Unregister custom navigation link `link_id`.
    pub fn unregister_custom_link(&mut self, link_id: u64) -> bool {
        self.custom_link_ids.remove(&link_id).is_some()
    }
}
