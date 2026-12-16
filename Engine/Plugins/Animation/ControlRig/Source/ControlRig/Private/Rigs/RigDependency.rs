use crate::rig_hierarchy_defines::FRigElementKey;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Directed element dependency record matching UE 6 FRigHierarchyDependencyRecord.
#[derive(Debug, Default, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct FRigHierarchyDependencyRecord {
    pub key: FRigElementKey,
    pub instruction_index: i32,
    pub vm_name: String,
}

/// Map from dependent element key to upstream dependency records.
pub type FRigHierarchyDependencyMap = BTreeMap<FRigElementKey, Vec<FRigHierarchyDependencyRecord>>;

/// Dependency provider interface matching UE 6 IRigDependenciesProvider.
pub trait IRigDependenciesProvider {
    /// Return forward dependencies (`element -> upstream elements it depends on`).
    fn rig_hierarchy_dependencies(&self) -> &FRigHierarchyDependencyMap;

    /// Return reverse dependencies (`element -> downstream elements depending on it`).
    fn reverse_rig_hierarchy_dependencies(&self) -> &FRigHierarchyDependencyMap;

    /// Invalidate cached dependency tables.
    fn invalidate_cache(&mut self);

    /// Return a hash representing the current dependency table state.
    fn hash_value(&self) -> u32;
}

/// Empty dependency provider returning no dependencies matching UE 6 FEmptyRigDependenciesProvider.
#[derive(Debug, Default, Clone)]
pub struct FEmptyRigDependenciesProvider {
    empty: FRigHierarchyDependencyMap,
}

impl IRigDependenciesProvider for FEmptyRigDependenciesProvider {
    /// Return empty forward dependency map.
    fn rig_hierarchy_dependencies(&self) -> &FRigHierarchyDependencyMap {
        &self.empty
    }

    /// Return empty reverse dependency map.
    fn reverse_rig_hierarchy_dependencies(&self) -> &FRigHierarchyDependencyMap {
        &self.empty
    }

    /// No-op cache invalidation.
    fn invalidate_cache(&mut self) {}

    /// Return zero hash.
    fn hash_value(&self) -> u32 {
        0
    }
}

/// VM-derived dependency provider matching UE 6 FRigDependenciesProviderForVM / ForControlRig.
#[derive(Debug, Default, Clone)]
pub struct FRigDependenciesProviderForVM {
    pub event_name: String,
    pub follow_variables: bool,
    pub interactive_dialog_enabled: bool,
    cached_dependencies: FRigHierarchyDependencyMap,
    cached_reverse_dependencies: FRigHierarchyDependencyMap,
    records_hash: u32,
}

impl FRigDependenciesProviderForVM {
    /// Record a dependency edge `dependent -> upstream` and update the reverse map and hash.
    pub fn add_dependency(
        &mut self,
        dependent: FRigElementKey,
        upstream: FRigHierarchyDependencyRecord,
    ) {
        self.records_hash = self
            .records_hash
            .wrapping_mul(31)
            .wrapping_add(dependent.persistent_hash())
            .wrapping_add(upstream.key.persistent_hash());
        let rev_record = FRigHierarchyDependencyRecord {
            key: dependent.clone(),
            instruction_index: upstream.instruction_index,
            vm_name: upstream.vm_name.clone(),
        };
        let upstream_key = upstream.key.clone();
        self.cached_dependencies
            .entry(dependent)
            .or_default()
            .push(upstream);
        self.cached_reverse_dependencies
            .entry(upstream_key)
            .or_default()
            .push(rev_record);
    }

    /// Return true when making `parent` drive `child` would create a dependency cycle.
    pub fn can_cause_cycle(&self, parent: &FRigElementKey, child: &FRigElementKey) -> bool {
        if parent == child {
            return true;
        }
        let mut visited = BTreeSet::new();
        let mut queue = VecDeque::new();
        queue.push_back(parent.clone());
        while let Some(current) = queue.pop_front() {
            if !visited.insert(current.clone()) {
                continue;
            }
            if let Some(deps) = self.cached_dependencies.get(&current) {
                for rec in deps {
                    if &rec.key == child {
                        return true;
                    }
                    queue.push_back(rec.key.clone());
                }
            }
        }
        false
    }
}

impl IRigDependenciesProvider for FRigDependenciesProviderForVM {
    /// Borrow cached forward dependencies.
    fn rig_hierarchy_dependencies(&self) -> &FRigHierarchyDependencyMap {
        &self.cached_dependencies
    }

    /// Borrow cached reverse dependencies.
    fn reverse_rig_hierarchy_dependencies(&self) -> &FRigHierarchyDependencyMap {
        &self.cached_reverse_dependencies
    }

    /// Clear cached dependency maps and reset hash.
    fn invalidate_cache(&mut self) {
        self.cached_dependencies.clear();
        self.cached_reverse_dependencies.clear();
        self.records_hash = 0;
    }

    /// Return the current dependency map hash.
    fn hash_value(&self) -> u32 {
        self.records_hash
    }
}
