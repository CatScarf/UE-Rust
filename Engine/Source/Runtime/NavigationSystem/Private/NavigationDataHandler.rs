use crate::navigation_dirty_areas_controller::{
    FNavigationDirtyAreasController, FNavigationDirtyFlags,
};
use crate::navigation_octree::FNavigationOctreeElement;
use crate::navigation_octree_controller::FNavigationOctreeController;
use crate::navigation_system_types::FNavBox;

/// Coordinates octree element registration and dirty-area invalidation matching UE 6 FNavigationDataHandler.
#[derive(Debug, Default, Clone)]
pub struct FNavigationDataHandler {
    pub octree_controller: FNavigationOctreeController,
    pub dirty_areas_controller: FNavigationDirtyAreasController,
}

impl FNavigationDataHandler {
    /// Register a navigation element in the octree and mark its bounding box dirty.
    pub fn register_nav_octree_element(
        &mut self,
        element: FNavigationOctreeElement,
        flags: FNavigationDirtyFlags,
    ) {
        let bounds = element.bounds;
        let id = element.element_id;
        self.octree_controller.add_or_update(element);
        self.dirty_areas_controller.add_area(bounds, flags, id);
    }

    /// Unregister an element from the octree and invalidate its former bounding box.
    pub fn unregister_nav_octree_element(
        &mut self,
        element_id: u64,
        flags: FNavigationDirtyFlags,
    ) -> bool {
        let Some(old_bounds) = self.octree_controller.remove_nav_object(element_id) else {
            return false;
        };
        self.dirty_areas_controller
            .add_area(old_bounds, flags, element_id);
        true
    }

    /// Update an element's bounds and dirty both its old and new bounding boxes.
    pub fn update_nav_octree_element_bounds(
        &mut self,
        element_id: u64,
        new_bounds: FNavBox,
        flags: FNavigationDirtyFlags,
    ) -> bool {
        let old_bounds = self
            .octree_controller
            .nav_octree
            .as_ref()
            .and_then(|o| o.object_to_index.get(&element_id).copied())
            .and_then(|idx| self.octree_controller.nav_octree.as_ref()?.elements[idx].as_ref())
            .map(|e| e.bounds);
        let updated = self
            .octree_controller
            .nav_octree
            .as_mut()
            .is_some_and(|o| o.update_node_bounds(element_id, new_bounds));
        if updated {
            if let Some(old_b) = old_bounds {
                self.dirty_areas_controller
                    .add_area(old_b, flags, element_id);
            }
            self.dirty_areas_controller
                .add_area(new_bounds, flags, element_id);
        }
        updated
    }
}
