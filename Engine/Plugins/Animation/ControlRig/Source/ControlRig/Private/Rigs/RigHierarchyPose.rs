use crate::rig_hierarchy_cache::FCachedRigElement;
use crate::rig_hierarchy_defines::FRigElementKey;
use std::collections::BTreeMap;
use ue_core::transform::FTransform;

/// Single element pose snapshot matching UE 6 FRigPoseElement.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigPoseElement {
    pub index: FCachedRigElement,
    pub global_transform: FTransform,
    pub local_transform: FTransform,
    pub preferred_euler_angle: [f64; 3],
    pub active_parent: FRigElementKey,
    pub curve_value: f32,
}

impl Default for FRigPoseElement {
    /// Construct an identity pose element with zero curve value.
    fn default() -> Self {
        Self {
            index: FCachedRigElement::default(),
            global_transform: FTransform::identity(),
            local_transform: FTransform::identity(),
            preferred_euler_angle: [0.0; 3],
            active_parent: FRigElementKey::default(),
            curve_value: 0.0,
        }
    }
}

/// Complete hierarchy pose snapshot with lazy key-to-index cache matching UE 6 FRigPose.
#[derive(Debug, Clone)]
pub struct FRigPose {
    pub elements: Vec<FRigPoseElement>,
    pub hierarchy_topology_version: i32,
    pub pose_hash: i32,
    key_to_index: BTreeMap<FRigElementKey, usize>,
}

impl Default for FRigPose {
    /// Construct an empty pose snapshot with sentinel topology and pose hashes.
    fn default() -> Self {
        Self {
            elements: Vec::new(),
            hierarchy_topology_version: -1,
            pose_hash: -1,
            key_to_index: BTreeMap::new(),
        }
    }
}

impl FRigPose {
    /// Clear all stored pose elements and key cache.
    pub fn reset(&mut self) {
        self.elements.clear();
        self.key_to_index.clear();
    }

    /// Return the number of elements in this pose.
    pub fn len(&self) -> usize {
        self.elements.len()
    }

    /// Return true when the pose contains no elements.
    pub fn is_empty(&self) -> bool {
        self.elements.is_empty()
    }

    /// Rebuild the key-to-index lookup cache from `elements`.
    pub fn rebuild_index(&mut self) {
        self.key_to_index.clear();
        for (idx, elem) in self.elements.iter().enumerate() {
            self.key_to_index.insert(elem.index.key.clone(), idx);
        }
    }

    /// Look up an element's index in `elements`, falling back to linear scan if cache is stale.
    pub fn index_of(&self, key: &FRigElementKey) -> Option<usize> {
        if let Some(&idx) = self.key_to_index.get(key)
            && self.elements.get(idx).is_some_and(|e| &e.index.key == key)
        {
            return Some(idx);
        }
        self.elements.iter().position(|e| &e.index.key == key)
    }

    /// Return true when this pose contains an entry for `key`.
    pub fn contains(&self, key: &FRigElementKey) -> bool {
        self.index_of(key).is_some()
    }
}
