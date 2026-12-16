use crate::rig_hierarchy_defines::{FRigComponentKey, FRigElementKey};
use crate::rig_hierarchy_topology::FRigHierarchyTopology;
use std::collections::BTreeMap;

/// Version-checked cached element index matching UE 6 FCachedRigElement.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FCachedRigElement {
    pub key: FRigElementKey,
    index: u16,
    container_version: i32,
}

impl Default for FCachedRigElement {
    /// Construct an invalidated cached rig element handle.
    fn default() -> Self {
        Self {
            key: FRigElementKey::default(),
            index: u16::MAX,
            container_version: -1,
        }
    }
}

impl FCachedRigElement {
    /// Construct a cache handle and immediately resolve against `topology`.
    pub fn new(
        key: FRigElementKey,
        topology: &FRigHierarchyTopology,
        force_store_key: bool,
    ) -> Self {
        let mut cache = Self::default();
        cache.update_cache_for_key(&key, topology);
        if force_store_key {
            cache.key = key;
        }
        cache
    }

    /// Return true when the cached index and element key are valid.
    pub fn is_valid(&self) -> bool {
        self.index != u16::MAX && self.key.is_valid()
    }

    /// Invalidate the cached index while keeping the stored key.
    pub fn invalidate(&mut self) {
        self.index = u16::MAX;
        self.container_version = -1;
    }

    /// Reset both key and cached index.
    pub fn reset(&mut self) {
        self.key = FRigElementKey::default();
        self.invalidate();
    }

    /// Return the cached element index, or `None` when invalid.
    pub fn index(&self) -> Option<usize> {
        (self.index != u16::MAX).then_some(usize::from(self.index))
    }

    /// Refresh the cached index against `topology` when topology version changed.
    pub fn update_cache(&mut self, topology: &FRigHierarchyTopology) -> bool {
        let version = topology.topology_version.version() as i32;
        if self.container_version == version && self.is_valid() {
            return true;
        }
        if let Some(idx) = topology.index_of(&self.key)
            && idx < usize::from(u16::MAX)
        {
            self.index = idx as u16;
            self.container_version = version;
            return true;
        }
        self.invalidate();
        false
    }

    /// Switch target key if changed and refresh the cached index against `topology`.
    pub fn update_cache_for_key(
        &mut self,
        key: &FRigElementKey,
        topology: &FRigHierarchyTopology,
    ) -> bool {
        if &self.key != key {
            self.key = key.clone();
            self.invalidate();
        }
        self.update_cache(topology)
    }
}

/// Version-checked cached component index matching UE 6 FCachedRigComponent.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FCachedRigComponent {
    pub cached_element: FCachedRigElement,
    pub name: String,
    index: u16,
}

impl Default for FCachedRigComponent {
    /// Construct an invalidated cached component handle.
    fn default() -> Self {
        Self {
            cached_element: FCachedRigElement::default(),
            name: String::new(),
            index: u16::MAX,
        }
    }
}

impl FCachedRigComponent {
    /// Return true when both element and component indices are valid.
    pub fn is_valid(&self) -> bool {
        self.index != u16::MAX && self.cached_element.is_valid()
    }

    /// Return the full component key.
    pub fn component_key(&self) -> FRigComponentKey {
        FRigComponentKey::new(self.cached_element.key.clone(), self.name.clone())
    }

    /// Return the cached component index if valid.
    pub fn index(&self) -> Option<usize> {
        (self.index != u16::MAX).then_some(usize::from(self.index))
    }

    /// Refresh the cached component index against `topology`.
    pub fn update_cache(&mut self, topology: &FRigHierarchyTopology) -> bool {
        if !self.cached_element.update_cache(topology) {
            self.index = u16::MAX;
            return false;
        }
        let comp_key = self.component_key();
        if let Some(&idx) = topology.component_index_lookup.get(&comp_key)
            && idx < usize::from(u16::MAX)
        {
            self.index = idx as u16;
            return true;
        }
        self.index = u16::MAX;
        false
    }
}

/// Connector-to-target element key redirection table matching UE 6 FRigElementKeyRedirector.
#[derive(Debug, Clone)]
pub struct FRigElementKeyRedirector {
    internal_to_external: BTreeMap<FRigElementKey, Vec<FCachedRigElement>>,
    external_keys: BTreeMap<FRigElementKey, Vec<FRigElementKey>>,
    hash: u32,
}

impl Default for FRigElementKeyRedirector {
    /// Construct an empty redirector with UE 6's `u32::MAX` initial hash sentinel.
    fn default() -> Self {
        Self {
            internal_to_external: BTreeMap::new(),
            external_keys: BTreeMap::new(),
            hash: u32::MAX,
        }
    }
}

impl FRigElementKeyRedirector {
    /// Build a redirector from a key map resolved against `topology`.
    pub fn from_map(
        map: &BTreeMap<FRigElementKey, Vec<FRigElementKey>>,
        topology: &FRigHierarchyTopology,
    ) -> Self {
        let mut redirector = Self::default();
        for (source, targets) in map {
            redirector.add(source.clone(), targets, topology);
        }
        redirector
    }

    /// Add one source-to-target redirection entry and update the deterministic redirector hash.
    pub fn add(
        &mut self,
        source: FRigElementKey,
        targets: &[FRigElementKey],
        topology: &FRigHierarchyTopology,
    ) {
        if !source.is_valid() || targets.is_empty() || targets.iter().any(|t| !t.is_valid()) {
            return;
        }
        let cached: Vec<FCachedRigElement> = targets
            .iter()
            .map(|k| FCachedRigElement::new(k.clone(), topology, true))
            .collect();
        self.hash = self
            .hash
            .wrapping_mul(31)
            .wrapping_add(source.persistent_hash());
        for t in targets {
            self.hash = self.hash.wrapping_mul(31).wrapping_add(t.persistent_hash());
        }
        self.internal_to_external.insert(source.clone(), cached);
        self.external_keys.insert(source, targets.to_vec());
    }

    /// Return true when `key` has a registered redirection.
    pub fn contains(&self, key: &FRigElementKey) -> bool {
        self.internal_to_external.contains_key(key)
    }

    /// Look up cached external targets for an internal connector key.
    pub fn find(&self, key: &FRigElementKey) -> Option<&[FCachedRigElement]> {
        self.internal_to_external.get(key).map(Vec::as_slice)
    }

    /// Look up external target keys for an internal connector key.
    pub fn find_external_keys(&self, key: &FRigElementKey) -> Option<&[FRigElementKey]> {
        self.external_keys.get(key).map(Vec::as_slice)
    }

    /// Reverse-lookup the first internal key redirected to `external_key`.
    pub fn find_reverse(&self, external_key: &FRigElementKey) -> Option<&FRigElementKey> {
        self.external_keys
            .iter()
            .find(|(_, targets)| targets.contains(external_key))
            .map(|(src, _)| src)
    }

    /// Return the redirector content hash.
    pub fn hash_value(&self) -> u32 {
        self.hash
    }
}
