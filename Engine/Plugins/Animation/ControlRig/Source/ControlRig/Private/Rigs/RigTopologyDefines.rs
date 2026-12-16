use crate::rig_hierarchy_defines::ERigElementType;
use crate::rig_hierarchy_element_defines::{ERigTransformStorageType, ERigTransformType};

/// Number of dense element type buckets tracked by FRigHierarchyElementsInfo.
pub const NUM_RIG_ELEMENT_TYPES: usize = 7;

/// Monotonic version counter matching UE 6 FHierarchyVersionData.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FHierarchyVersionData {
    version: u32,
}

impl FHierarchyVersionData {
    /// Return the current monotonic version value.
    pub const fn version(&self) -> u32 {
        self.version
    }

    /// Reset the counter to `value`.
    pub fn reset(&mut self, value: u32) {
        self.version = value;
    }

    /// Increment the counter by `delta` and return the new version.
    pub fn increment(&mut self, delta: u32) -> u32 {
        self.version = self.version.wrapping_add(delta);
        self.version
    }
}

/// Per-type element counts and transform storage layout offsets matching UE 6 FRigHierarchyElementsInfo.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigHierarchyElementsInfo {
    num_elements_by_type: [u32; NUM_RIG_ELEMENT_TYPES],
    num_components: u32,
    num_elements: u32,
    num_transforms: u32,
    num_rig_transforms: u32,
    transform_offset_per_type: [u32; NUM_RIG_ELEMENT_TYPES],
    topology_required_memory: u32,
}

impl FRigHierarchyElementsInfo {
    /// Transform storage slots per element type: Bone(1), Null(1), Control(3), Reference(1), Socket(1), Curve(0), Connector(0).
    const TRANSFORM_STRIDE_PER_TYPE: [u32; NUM_RIG_ELEMENT_TYPES] = [1, 1, 3, 1, 1, 0, 0];

    /// Approximate per-element byte footprint for pre-sizing slab allocations.
    const ELEMENT_SIZE_PER_TYPE: [u32; NUM_RIG_ELEMENT_TYPES] = [128, 160, 512, 144, 144, 64, 192];

    /// Map a single-bit ERigElementType to UE 6's dense serialization bucket index (0..7).
    pub const fn element_type_to_index(element_type: ERigElementType) -> Option<usize> {
        match element_type {
            ERigElementType::Bone => Some(0),
            ERigElementType::Null => Some(1),
            ERigElementType::Control => Some(2),
            ERigElementType::Reference => Some(3),
            ERigElementType::Socket => Some(4),
            ERigElementType::Curve => Some(5),
            ERigElementType::Connector => Some(6),
            ERigElementType::None | ERigElementType::Physics => None,
        }
    }

    /// Construct element info from bone, curve, and control counts (used by FKControlRig).
    pub fn from_counts(num_bones: u32, num_curves: u32, num_controls: u32) -> Self {
        let mut info = Self::default();
        info.add_elements_type(ERigElementType::Bone, num_bones);
        info.add_elements_type(ERigElementType::Curve, num_curves);
        info.add_elements_type(ERigElementType::Control, num_controls);
        info
    }

    /// Construct element info from a full 7-bucket count array.
    pub fn from_type_counts(counts: [u32; NUM_RIG_ELEMENT_TYPES]) -> Self {
        let mut info = Self {
            num_elements_by_type: counts,
            ..Self::default()
        };
        info.recalculate_layout();
        info
    }

    /// Reset all counts and offsets to zero.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Add `count` elements of `element_type` and refresh offsets and memory estimate.
    pub fn add_elements_type(&mut self, element_type: ERigElementType, count: u32) {
        if let Some(idx) = Self::element_type_to_index(element_type) {
            self.num_elements_by_type[idx] = self.num_elements_by_type[idx].saturating_add(count);
            self.recalculate_layout();
        }
    }

    /// Subtract `count` elements of `element_type` and refresh offsets and memory estimate.
    pub fn remove_elements_type(&mut self, element_type: ERigElementType, count: u32) {
        if let Some(idx) = Self::element_type_to_index(element_type) {
            self.num_elements_by_type[idx] = self.num_elements_by_type[idx].saturating_sub(count);
            self.recalculate_layout();
        }
    }

    /// Return the total number of elements across all types.
    pub const fn num_elements(&self) -> u32 {
        self.num_elements
    }

    /// Return the total number of FTransform slots (4 transform types per rig transform).
    pub const fn num_transforms(&self) -> u32 {
        self.num_transforms
    }

    /// Return the count of elements of a specific type.
    pub const fn num_of_type(&self, element_type: ERigElementType) -> u32 {
        match Self::element_type_to_index(element_type) {
            Some(idx) => self.num_elements_by_type[idx],
            None => 0,
        }
    }

    /// Return the count of elements that carry transform storage.
    pub const fn num_transform_elements(&self) -> u32 {
        self.num_elements
            .saturating_sub(self.num_elements_by_type[5])
            .saturating_sub(self.num_elements_by_type[6])
    }

    /// Return the estimated topology slab memory in bytes.
    pub const fn topology_required_memory(&self) -> u32 {
        self.topology_required_memory
    }

    /// Return the component count.
    pub const fn num_components(&self) -> u32 {
        self.num_components
    }

    /// Increment the tracked component count.
    pub fn increment_component_count(&mut self) {
        self.num_components = self.num_components.saturating_add(1);
    }

    /// Decrement the tracked component count saturating at zero.
    pub fn decrement_component_count(&mut self) {
        self.num_components = self.num_components.saturating_sub(1);
    }

    /// Compute the flat transform storage index for `(element_type, sub_index, storage, transform)`.
    pub fn transform_index(
        &self,
        element_type: ERigElementType,
        sub_index: usize,
        storage_type: ERigTransformStorageType,
        transform_type: ERigTransformType,
    ) -> Option<usize> {
        let type_idx = Self::element_type_to_index(element_type)?;
        let stride = Self::TRANSFORM_STRIDE_PER_TYPE[type_idx] as usize;
        let storage_idx = storage_type as usize;
        if stride == 0 || storage_idx >= stride {
            return None;
        }
        let base = self.transform_offset_per_type[type_idx] as usize;
        let rig_transform_idx = base + sub_index * stride + storage_idx;
        Some(rig_transform_idx * 4 + transform_type as usize)
    }

    /// Recompute aggregate counts, transform offsets, and required memory bytes.
    fn recalculate_layout(&mut self) {
        let mut total_elems = 0u32;
        let mut rig_transform_cursor = 0u32;
        let mut bytes = 0u32;
        for i in 0..NUM_RIG_ELEMENT_TYPES {
            let count = self.num_elements_by_type[i];
            total_elems = total_elems.saturating_add(count);
            self.transform_offset_per_type[i] = rig_transform_cursor;
            rig_transform_cursor = rig_transform_cursor
                .saturating_add(count.saturating_mul(Self::TRANSFORM_STRIDE_PER_TYPE[i]));
            bytes = bytes.saturating_add(count.saturating_mul(Self::ELEMENT_SIZE_PER_TYPE[i]));
        }
        self.num_elements = total_elems;
        self.num_rig_transforms = rig_transform_cursor;
        self.num_transforms = rig_transform_cursor.saturating_mul(4);
        self.topology_required_memory = bytes;
    }
}
