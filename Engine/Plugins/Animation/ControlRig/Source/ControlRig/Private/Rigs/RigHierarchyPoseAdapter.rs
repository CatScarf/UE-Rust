use crate::rig_hierarchy_topology::FRigHierarchyTopology;

/// Base link state for hierarchy pose adapters matching UE 6 FRigHierarchyPoseAdapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FRigHierarchyPoseAdapter {
    pub linked: bool,
    pub last_storage_layout_version: u32,
}

impl Default for FRigHierarchyPoseAdapter {
    /// Construct an unlinked pose adapter with UE 6's `u32::MAX` layout version sentinel.
    fn default() -> Self {
        Self {
            linked: false,
            last_storage_layout_version: u32::MAX,
        }
    }
}

impl FRigHierarchyPoseAdapter {
    /// Record link establishment against `topology` and capture its storage layout version.
    pub fn post_linked(&mut self, topology: &FRigHierarchyTopology) {
        self.linked = true;
        self.last_storage_layout_version = topology.storage_layout_version.version();
    }

    /// Prepare for unlinking from the current hierarchy.
    pub fn pre_unlinked(&mut self) {
        self.last_storage_layout_version = u32::MAX;
    }

    /// Finalize unlinking from the hierarchy.
    pub fn post_unlinked(&mut self) {
        self.linked = false;
    }

    /// Return true when linked and the topology's storage layout version matches.
    pub fn is_up_to_date(&self, topology: &FRigHierarchyTopology) -> bool {
        self.linked && self.last_storage_layout_version == topology.storage_layout_version.version()
    }
}
