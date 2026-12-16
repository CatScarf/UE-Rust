use crate::rig_vm_string_utils::split_node_path_at_end;
use crate::rig_vm_variant::{hash_combine_u32, hash_str_u32};
use std::collections::BTreeMap;

/// Default pin category name matching UE 6 FRigVMPinCategory::GetDefaultCategoryName.
pub const DEFAULT_PIN_CATEGORY_NAME: &str = "Default";

/// Grouped pin category descriptor matching UE 6 FRigVMPinCategory.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct FRigVMPinCategory {
    pub path: String,
    pub elements: Vec<String>,
    pub expanded_by_default: bool,
}

impl Default for FRigVMPinCategory {
    /// Construct an empty pin category expanded by default.
    fn default() -> Self {
        Self {
            path: String::new(),
            elements: Vec::new(),
            expanded_by_default: true,
        }
    }
}

impl FRigVMPinCategory {
    /// Return the leaf category name after the last '|' separator.
    pub fn get_name(&self) -> &str {
        split_node_path_at_end(&self.path).map_or(self.path.as_str(), |(_, right)| right)
    }

    /// Return true when this category represents the default pin category.
    pub fn is_default_category(&self) -> bool {
        self.path.eq_ignore_ascii_case(DEFAULT_PIN_CATEGORY_NAME)
    }

    /// Compute the deterministic hash matching UE 6 GetTypeHash(FRigVMPinCategory).
    pub fn type_hash(&self) -> u32 {
        let mut h = hash_str_u32(&self.path);
        for elem in &self.elements {
            h = hash_combine_u32(h, hash_str_u32(elem));
        }
        hash_combine_u32(h, u32::from(self.expanded_by_default))
    }
}

/// Node pin layout metadata matching UE 6 FRigVMNodeLayout.
#[derive(Debug, Default, Clone)]
pub struct FRigVMNodeLayout {
    pub categories: Vec<FRigVMPinCategory>,
    pub pin_index_in_category: BTreeMap<String, i32>,
    pub display_names: BTreeMap<String, String>,
}

impl FRigVMNodeLayout {
    /// Clear all categories, indices, and display name overrides.
    pub fn reset(&mut self) {
        self.categories.clear();
        self.pin_index_in_category.clear();
        self.display_names.clear();
    }

    /// Return true when at least one category contains an element.
    pub fn is_valid(&self) -> bool {
        self.categories.iter().any(|c| !c.elements.is_empty())
    }

    /// Find the category path containing the given pin element path.
    pub fn find_category(&self, element: &str) -> Option<&str> {
        self.categories
            .iter()
            .find(|c| c.elements.iter().any(|e| e == element))
            .map(|c| c.path.as_str())
    }

    /// Look up an optional custom display name for a pin element path.
    pub fn find_display_name(&self, element: &str) -> Option<&str> {
        self.display_names.get(element).map(String::as_str)
    }

    /// Compute the deterministic hash across categories, indices, and display names.
    pub fn type_hash(&self) -> u32 {
        let mut h = 0u32;
        for cat in &self.categories {
            h = hash_combine_u32(h, cat.type_hash());
        }
        for (k, &v) in &self.pin_index_in_category {
            h = hash_combine_u32(h, hash_combine_u32(hash_str_u32(k), v as u32));
        }
        for (k, v) in &self.display_names {
            h = hash_combine_u32(h, hash_combine_u32(hash_str_u32(k), hash_str_u32(v)));
        }
        h
    }
}

impl PartialEq for FRigVMNodeLayout {
    /// Compare layouts by deterministic hash matching UE 6 operator==.
    fn eq(&self, other: &Self) -> bool {
        self.type_hash() == other.type_hash()
    }
}

impl Eq for FRigVMNodeLayout {}
