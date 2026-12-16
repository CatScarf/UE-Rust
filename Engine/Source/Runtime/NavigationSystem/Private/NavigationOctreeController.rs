use crate::navigation_octree::{FNavigationOctree, FNavigationOctreeElement};
use crate::navigation_system_types::FNavBox;
use std::collections::BTreeSet;

/// Pending octree mutation operation matching UE 6 FNavigationOctreeController::EOctreeUpdateMode.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EOctreeUpdateMode {
    #[default]
    OctreeUpdateDefault = 0,
    OctreeUpdateGeometry = 1,
    OctreeUpdateModifiers = 2,
    OctreeUpdateRefresh = 4,
    OctreeUpdateParentChain = 8,
}

/// Controller owning an FNavigationOctree and pending child-update queue matching UE 6 FNavigationOctreeController.
#[derive(Debug, Default, Clone)]
pub struct FNavigationOctreeController {
    pub nav_octree: Option<FNavigationOctree>,
    pub pending_octree_updates: BTreeSet<u64>,
    pub octree_update_mode: EOctreeUpdateMode,
}

impl FNavigationOctreeController {
    /// Allocate or reset the backing FNavigationOctree.
    pub fn reset(&mut self) {
        self.nav_octree = Some(FNavigationOctree::default());
        self.pending_octree_updates.clear();
    }

    /// Return true when `element_id` is currently stored inside the octree.
    pub fn has_nav_object(&self, element_id: u64) -> bool {
        self.nav_octree
            .as_ref()
            .is_some_and(|o| o.object_to_index.contains_key(&element_id))
    }

    /// Return true when `element_id` has a pending octree update queued.
    pub fn has_pending_object_update(&self, element_id: u64) -> bool {
        self.pending_octree_updates.contains(&element_id)
    }

    /// Queue `element_id` for deferred octree refresh.
    pub fn queue_update(&mut self, element_id: u64) {
        self.pending_octree_updates.insert(element_id);
    }

    /// Insert or update `element` directly in the owned octree and clear any pending entry.
    pub fn add_or_update(&mut self, element: FNavigationOctreeElement) {
        self.pending_octree_updates.remove(&element.element_id);
        self.nav_octree
            .get_or_insert_with(FNavigationOctree::default)
            .add_node(element);
    }

    /// Remove `element_id` from the owned octree and pending update set.
    pub fn remove_nav_object(&mut self, element_id: u64) -> Option<FNavBox> {
        self.pending_octree_updates.remove(&element_id);
        self.nav_octree
            .as_mut()?
            .remove_node(element_id)
            .map(|e| e.bounds)
    }
}
