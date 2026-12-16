use crate::rig_hierarchy_components::FRigBaseComponentTopologyData;
use crate::rig_hierarchy_defines::{
    ERigElementType, FRigComponentKey, FRigElementKey, persistent_name_hash,
};
use crate::rig_hierarchy_elements::FRigBaseElement;
use crate::rig_hierarchy_memory::FLocalBlockAllocator;
use crate::rig_promise::FRigSpawnKey;
use crate::rig_topology_defines::{FHierarchyVersionData, FRigHierarchyElementsInfo};
use std::collections::BTreeMap;

/// Structural topology side of URigHierarchy matching UE 6 FRigHierarchyTopology.
#[derive(Debug, Default, Clone)]
pub struct FRigHierarchyTopology {
    pub elements: Vec<FRigBaseElement>,
    pub element_index_lookup: BTreeMap<FRigElementKey, usize>,
    pub components: Vec<FRigBaseComponentTopologyData>,
    pub component_index_lookup: BTreeMap<FRigComponentKey, usize>,
    pub spawn_keys: Vec<FRigSpawnKey>,
    pub elements_info: FRigHierarchyElementsInfo,
    pub topology_version: FHierarchyVersionData,
    pub storage_layout_version: FHierarchyVersionData,
    pub allocator: FLocalBlockAllocator,
    cached_content_hash: u32,
    cached_at_version: u32,
}

impl FRigHierarchyTopology {
    /// Clear all elements, components, and lookup indices while bumping topology version.
    pub fn reset(&mut self) {
        self.elements.clear();
        self.element_index_lookup.clear();
        self.components.clear();
        self.component_index_lookup.clear();
        self.spawn_keys.clear();
        self.elements_info.reset();
        self.topology_version.increment(1);
    }

    /// Pre-size storage and slab allocator using expected element counts.
    pub fn initialize(&mut self, info: &FRigHierarchyElementsInfo) {
        self.reset();
        self.elements.reserve(info.num_elements() as usize);
        self.allocator
            .reset(info.topology_required_memory() as usize);
    }

    /// Return the index of `key` in `spawn_keys`, inserting it if not yet present.
    pub fn find_or_add_spawn_key_index(&mut self, key: FRigSpawnKey) -> usize {
        if let Some(pos) = self.spawn_keys.iter().position(|k| k == &key) {
            return pos;
        }
        let idx = self.spawn_keys.len();
        self.spawn_keys.push(key);
        idx
    }

    /// Look up a spawn key by dense index.
    pub fn spawn_key(&self, index: usize) -> Option<&FRigSpawnKey> {
        self.spawn_keys.get(index)
    }

    /// Register a new element, assigning its index, sub-index, and updating lookup tables.
    pub fn add_element(&mut self, mut element: FRigBaseElement) -> usize {
        let idx = self.elements.len();
        let elem_type = element.base.key.element_type;
        let sub_idx = self.elements_info.num_of_type(elem_type) as usize;
        element.base.index = idx as i32;
        element.base.sub_index = sub_idx as i32;
        self.element_index_lookup
            .insert(element.base.key.clone(), idx);
        self.elements_info.add_elements_type(elem_type, 1);
        self.elements.push(element);
        self.topology_version.increment(1);
        idx
    }

    /// Look up an element index by key.
    pub fn index_of(&self, key: &FRigElementKey) -> Option<usize> {
        self.element_index_lookup.get(key).copied()
    }

    /// Count elements matching `element_type`.
    pub fn num_elements_of_type(&self, element_type: ERigElementType) -> usize {
        self.elements_info.num_of_type(element_type) as usize
    }

    /// Compute a deterministic structural content hash over element keys and parent links.
    pub fn compute_topology_hash(&self, include_transient_controls: bool) -> u32 {
        let mut hash: u32 = 2_166_136_261;
        for element in &self.elements {
            if !include_transient_controls && element.is_transient_control() {
                continue;
            }
            hash = hash
                .wrapping_mul(16_777_619)
                .wrapping_add(element.base.key.persistent_hash());
            if let Some(parent_idx) = element.single_parent_index()
                && let Some(parent) = self.elements.get(parent_idx)
            {
                hash = hash
                    .wrapping_mul(31)
                    .wrapping_add(persistent_name_hash(&parent.base.key.name));
            }
        }
        for comp in &self.components {
            hash = hash
                .wrapping_mul(16_777_619)
                .wrapping_add(persistent_name_hash(&comp.key.name))
                .wrapping_add(comp.struct_hash);
        }
        hash
    }

    /// Return the cached topology hash, recomputing when topology version has advanced.
    pub fn topology_hash(&mut self) -> u32 {
        let ver = self.topology_version.version();
        if self.cached_at_version != ver || self.cached_content_hash == 0 {
            self.cached_content_hash = self.compute_topology_hash(true);
            self.cached_at_version = ver;
        }
        self.cached_content_hash
    }

    /// Stamp a pre-computed content hash into the versioned cache.
    pub fn stamp_content_hash_cache(&mut self, hash: u32) {
        self.cached_content_hash = hash;
        self.cached_at_version = self.topology_version.version();
    }

    /// Compare structural equality of two topologies (ignoring runtime transform values).
    pub fn is_equal_to(&self, other: &Self) -> bool {
        if self.elements.len() != other.elements.len()
            || self.components.len() != other.components.len()
        {
            return false;
        }
        self.elements
            .iter()
            .zip(other.elements.iter())
            .all(|(a, b)| {
                a.base.key == b.base.key && a.single_parent_index() == b.single_parent_index()
            })
            && self
                .components
                .iter()
                .zip(other.components.iter())
                .all(|(a, b)| a.key == b.key && a.struct_hash == b.struct_hash)
    }
}
