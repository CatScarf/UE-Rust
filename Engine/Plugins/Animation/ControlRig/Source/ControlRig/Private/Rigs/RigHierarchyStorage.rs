use crate::rig_hierarchy_components::FRigBaseComponent;
use crate::rig_hierarchy_element_defines::FRigElementParentConstraintData;
use crate::rig_hierarchy_metadata::FRigHierarchyMetadataStorage;
use crate::rig_topology_defines::{FHierarchyVersionData, FRigHierarchyElementsInfo};
use ue_core::transform::FTransform;

/// Free-list backed stable-index SoA pool matching UE 6 FRigReusableElementStorage<T>.
#[derive(Debug, Clone)]
pub struct FRigReusableElementStorage<T> {
    slots: Vec<T>,
    free_indices: Vec<usize>,
}

impl<T> Default for FRigReusableElementStorage<T> {
    /// Construct an empty reusable element storage pool without requiring `T: Default`.
    fn default() -> Self {
        Self {
            slots: Vec::new(),
            free_indices: Vec::new(),
        }
    }
}

impl<T> FRigReusableElementStorage<T> {
    /// Reserve storage for at least `capacity` elements.
    pub fn reserve(&mut self, capacity: usize) {
        self.slots.reserve(capacity);
    }

    /// Clear all slots and free indices without releasing capacity.
    pub fn reset(&mut self) {
        self.slots.clear();
        self.free_indices.clear();
    }

    /// Allocate a slot initialized with `value` and return its stable index.
    pub fn allocate(&mut self, value: T) -> usize {
        if let Some(idx) = self.free_indices.pop() {
            self.slots[idx] = value;
            return idx;
        }
        let idx = self.slots.len();
        self.slots.push(value);
        idx
    }

    /// Release `index` back onto the free list for future reuse.
    pub fn free(&mut self, index: usize) {
        if index < self.slots.len() && !self.free_indices.contains(&index) {
            self.free_indices.push(index);
        }
    }

    /// Borrow the value at `index`.
    pub fn get(&self, index: usize) -> Option<&T> {
        self.slots.get(index)
    }

    /// Mutably borrow the value at `index`.
    pub fn get_mut(&mut self, index: usize) -> Option<&mut T> {
        self.slots.get_mut(index)
    }

    /// Return the backing array length including free holes.
    pub fn len(&self) -> usize {
        self.slots.len()
    }

    /// Return true when no slots have been allocated.
    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }
}

/// Runtime data side of URigHierarchy matching UE 6 FRigHierarchyStorage.
#[derive(Debug, Default, Clone)]
pub struct FRigHierarchyStorage {
    pub transforms: FRigReusableElementStorage<FTransform>,
    pub transforms_dirty: FRigReusableElementStorage<bool>,
    pub curves: FRigReusableElementStorage<f32>,
    pub curves_value_set: FRigReusableElementStorage<bool>,
    pub changed_curve_indices: Vec<i32>,
    pub components: Vec<FRigBaseComponent>,
    pub metadata_storage: FRigReusableElementStorage<FRigHierarchyMetadataStorage>,
    pub element_metadata_index_lookup: Vec<i32>,
    pub element_selected: Vec<bool>,
    pub reset_pose_is_filtered_out: Vec<bool>,
    pub parent_constraints: FRigReusableElementStorage<Vec<FRigElementParentConstraintData>>,
    pub metadata_version: FHierarchyVersionData,
    pub metadata_tag_version: FHierarchyVersionData,
    pub parent_weight_version: FHierarchyVersionData,
}

impl FRigHierarchyStorage {
    /// Clear all pools and reset version counters.
    pub fn reset(&mut self) {
        self.transforms.reset();
        self.transforms_dirty.reset();
        self.curves.reset();
        self.curves_value_set.reset();
        self.changed_curve_indices.clear();
        self.components.clear();
        self.metadata_storage.reset();
        self.element_metadata_index_lookup.clear();
        self.element_selected.clear();
        self.reset_pose_is_filtered_out.clear();
        self.parent_constraints.reset();
    }

    /// Pre-size storage pools based on topology element counts.
    pub fn initialize(&mut self, info: &FRigHierarchyElementsInfo) {
        self.reset();
        self.transforms.reserve(info.num_transforms() as usize);
        self.transforms_dirty
            .reserve(info.num_transforms() as usize);
        self.element_selected.reserve(info.num_elements() as usize);
        self.element_metadata_index_lookup
            .reserve(info.num_elements() as usize);
    }

    /// Allocate `count` transform and matching dirty-flag slots initialized to `default_value`.
    pub fn allocate_transforms(
        &mut self,
        count: usize,
        default_value: FTransform,
        start_dirty: bool,
    ) -> Vec<i32> {
        let mut indices = Vec::with_capacity(count);
        for _ in 0..count {
            let idx = self.transforms.allocate(default_value);
            let dirty_idx = self.transforms_dirty.allocate(start_dirty);
            debug_assert_eq!(idx, dirty_idx);
            indices.push(idx as i32);
        }
        indices
    }

    /// Allocate a synchronized curve value + value-set slot pair.
    pub fn allocate_curve(&mut self, initial_value: f32) -> usize {
        let idx = self.curves.allocate(initial_value);
        let flag_idx = self.curves_value_set.allocate(false);
        debug_assert_eq!(idx, flag_idx);
        idx
    }

    /// Ensure selection bit storage covers `element_index` and set its initial state.
    pub fn add_selected_data(&mut self, element_index: usize, selected: bool) {
        if self.element_selected.len() <= element_index {
            self.element_selected.resize(element_index + 1, false);
        }
        self.element_selected[element_index] = selected;
    }

    /// Return whether `element_index` is selected.
    pub fn is_element_selected(&self, element_index: usize) -> bool {
        self.element_selected
            .get(element_index)
            .copied()
            .unwrap_or(false)
    }

    /// Update the selection state of `element_index`.
    pub fn set_element_selected(&mut self, element_index: usize, selected: bool) {
        self.add_selected_data(element_index, selected);
    }

    /// Clear selection flags for all elements.
    pub fn clear_all_selections(&mut self) {
        self.element_selected.fill(false);
    }

    /// Ensure metadata lookup covers `element_index` initialized to `-1`.
    pub fn add_metadata_index_data(&mut self, element_index: usize) {
        if self.element_metadata_index_lookup.len() <= element_index {
            self.element_metadata_index_lookup
                .resize(element_index + 1, -1);
        }
        self.element_metadata_index_lookup[element_index] = -1;
    }
}
