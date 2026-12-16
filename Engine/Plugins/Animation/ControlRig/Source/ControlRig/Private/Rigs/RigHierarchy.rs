use crate::rig_hierarchy_cache::FCachedRigElement;
use crate::rig_hierarchy_defines::{
    ERigElementType, ERigHierarchyNotification, FRigElementKey, FRigNotificationSubject,
};
use crate::rig_hierarchy_element_defines::{ERigTransformStorageType, ERigTransformType};
use crate::rig_hierarchy_elements::{FRigBaseElement, FRigElementPayload};
use crate::rig_hierarchy_metadata::{FRigBaseMetadata, FRigMetadataValue};
use crate::rig_hierarchy_pose::{FRigPose, FRigPoseElement};
use crate::rig_hierarchy_storage::FRigHierarchyStorage;
use crate::rig_hierarchy_topology::FRigHierarchyTopology;
use rig_vm::rig_vm_function_math_transform::FRigVMFunctionMathTransformOps;
use rig_vm::rig_vm_math_library as math_lib;
use ue_core::transform::FTransform;

/// Transform stack entry category matching UE 6 ERigTransformStackEntryType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ERigTransformStackEntryType {
    #[default]
    TransformPose,
    ControlOffset,
    ControlShape,
    CurveValue,
}

/// Recorded transform edit entry for undo/debugging matching UE 6 FRigTransformStackEntry.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigTransformStackEntry {
    pub key: FRigElementKey,
    pub entry_type: ERigTransformStackEntryType,
    pub transform_type: ERigTransformType,
    pub old_transform: FTransform,
    pub new_transform: FTransform,
    pub affect_children: bool,
}

/// Core ControlRig runtime hierarchy combining COW-friendly topology and per-instance storage matching UE 6 URigHierarchy.
#[derive(Debug, Default, Clone)]
pub struct URigHierarchy {
    pub topology: FRigHierarchyTopology,
    pub storage: FRigHierarchyStorage,
    pub notifications: Vec<(ERigHierarchyNotification, FRigNotificationSubject)>,
}

impl URigHierarchy {
    pub const TAG_METADATA_NAME: &'static str = "Tags";
    pub const DESIRED_NAME_METADATA: &'static str = "DesiredName";
    pub const DESIRED_KEY_METADATA: &'static str = "DesiredKey";
    pub const MODULE_METADATA_NAME: &'static str = "Module";

    /// Reset all elements, runtime storage pools, and notification queues.
    pub fn reset(&mut self) {
        self.topology.reset();
        self.storage.reset();
        self.notifications.push((
            ERigHierarchyNotification::HierarchyReset,
            FRigNotificationSubject::default(),
        ));
    }

    /// Return the total number of elements in the hierarchy.
    pub fn num(&self) -> usize {
        self.topology.elements.len()
    }

    /// Look up an element's dense index by key.
    pub fn index_of(&self, key: &FRigElementKey) -> Option<usize> {
        self.topology.index_of(key)
    }

    /// Borrow an element by dense index.
    pub fn element(&self, index: usize) -> Option<&FRigBaseElement> {
        self.topology.elements.get(index)
    }

    /// Borrow an element by key.
    pub fn find(&self, key: &FRigElementKey) -> Option<&FRigBaseElement> {
        self.index_of(key)
            .and_then(|i| self.topology.elements.get(i))
    }

    /// Return all element keys matching `type_mask`.
    pub fn keys_by_type(&self, type_mask: u8) -> Vec<FRigElementKey> {
        self.topology
            .elements
            .iter()
            .filter(|e| e.base.key.is_type_of(type_mask))
            .map(|e| e.base.key.clone())
            .collect()
    }

    /// Return all currently selected element keys.
    pub fn selected_keys(&self) -> Vec<FRigElementKey> {
        self.topology
            .elements
            .iter()
            .enumerate()
            .filter(|(idx, _)| self.storage.is_element_selected(*idx))
            .map(|(_, e)| e.base.key.clone())
            .collect()
    }

    /// Return whether `key` is selected.
    pub fn is_selected(&self, key: &FRigElementKey) -> bool {
        self.index_of(key)
            .is_some_and(|i| self.storage.is_element_selected(i))
    }

    /// Return direct parent index of element at `index`, if any.
    pub fn first_parent_index(&self, index: usize) -> Option<usize> {
        let elem = self.topology.elements.get(index)?;
        match &elem.payload {
            FRigElementPayload::Bone { parent_index, .. }
            | FRigElementPayload::Reference { parent_index, .. }
            | FRigElementPayload::Socket { parent_index, .. } => *parent_index,
            FRigElementPayload::Null {
                parent_constraints_index,
                ..
            }
            | FRigElementPayload::Control {
                parent_constraints_index,
                ..
            } => parent_constraints_index
                .and_then(|ci| self.storage.parent_constraints.get(ci))
                .and_then(|list| list.first())
                .and_then(|c| {
                    (c.parent_element_index >= 0).then_some(c.parent_element_index as usize)
                }),
            FRigElementPayload::Curve { .. } | FRigElementPayload::Connector { .. } => None,
        }
    }

    /// Return direct child indices of `parent_index`.
    pub fn children_indices(&self, parent_index: usize) -> Vec<usize> {
        (0..self.topology.elements.len())
            .filter(|&i| self.first_parent_index(i) == Some(parent_index))
            .collect()
    }

    /// Compute and cache a transform slot (`InitialLocal`, `CurrentLocal`, `InitialGlobal`, `CurrentGlobal`).
    pub fn get_transform(&mut self, index: usize, transform_type: ERigTransformType) -> FTransform {
        let Some(elem) = self.topology.elements.get(index) else {
            return FTransform::identity();
        };
        let Some(slot) =
            elem.transform_storage_index(ERigTransformStorageType::Pose, transform_type)
        else {
            return FTransform::identity();
        };
        let slot_usize = slot as usize;
        let is_dirty = self
            .storage
            .transforms_dirty
            .get(slot_usize)
            .copied()
            .unwrap_or(false);
        if !is_dirty {
            return self
                .storage
                .transforms
                .get(slot_usize)
                .copied()
                .unwrap_or_else(FTransform::identity);
        }
        let sibling_type = transform_type.swap_local_and_global();
        let sibling = self.get_transform(index, sibling_type);
        let computed = if let Some(parent_idx) = self.first_parent_index(index) {
            let parent_global_type = if transform_type.is_initial() {
                ERigTransformType::InitialGlobal
            } else {
                ERigTransformType::CurrentGlobal
            };
            let parent_global = self.get_transform(parent_idx, parent_global_type);
            if transform_type.is_global() {
                FRigVMFunctionMathTransformOps::mul(&sibling, &parent_global)
            } else {
                math_lib::transform_get_relative(&sibling, &parent_global)
            }
        } else {
            sibling
        };
        if let Some(t) = self.storage.transforms.get_mut(slot_usize) {
            *t = computed;
        }
        if let Some(d) = self.storage.transforms_dirty.get_mut(slot_usize) {
            *d = false;
        }
        computed
    }

    /// Write a transform slot and mark its local/global counterpart and children dirty.
    pub fn set_transform(
        &mut self,
        index: usize,
        transform: FTransform,
        transform_type: ERigTransformType,
        affect_children: bool,
    ) {
        let Some((slot, sibling_slot)) = self.topology.elements.get(index).and_then(|e| {
            Some((
                e.transform_storage_index(ERigTransformStorageType::Pose, transform_type)? as usize,
                e.transform_storage_index(
                    ERigTransformStorageType::Pose,
                    transform_type.swap_local_and_global(),
                )? as usize,
            ))
        }) else {
            return;
        };
        if let Some(t) = self.storage.transforms.get_mut(slot) {
            *t = transform;
        }
        if let Some(d) = self.storage.transforms_dirty.get_mut(slot) {
            *d = false;
        }
        if let Some(d) = self.storage.transforms_dirty.get_mut(sibling_slot) {
            *d = true;
        }
        if affect_children {
            let dirty_type = if transform_type.is_initial() {
                ERigTransformType::InitialGlobal
            } else {
                ERigTransformType::CurrentGlobal
            };
            let children = self.children_indices(index);
            for child in children {
                self.mark_subtree_dirty(child, dirty_type);
            }
        }
    }

    /// Recursively mark `transform_type` dirty on `index` and all descendants.
    fn mark_subtree_dirty(&mut self, index: usize, transform_type: ERigTransformType) {
        if let Some(slot) =
            self.topology.elements.get(index).and_then(|e| {
                e.transform_storage_index(ERigTransformStorageType::Pose, transform_type)
            })
            && let Some(d) = self.storage.transforms_dirty.get_mut(slot as usize)
        {
            *d = true;
        }
        let children = self.children_indices(index);
        for child in children {
            self.mark_subtree_dirty(child, transform_type);
        }
    }

    /// Read a curve element's current float value.
    pub fn curve_value(&self, index: usize) -> Option<f32> {
        if let Some(FRigElementPayload::Curve {
            curve_storage_index,
        }) = self.topology.elements.get(index).map(|e| &e.payload)
            && *curve_storage_index >= 0
        {
            return self
                .storage
                .curves
                .get(*curve_storage_index as usize)
                .copied();
        }
        None
    }

    /// Write a curve element's current float value and mark it set.
    pub fn set_curve_value(&mut self, index: usize, value: f32) -> bool {
        let Some(FRigElementPayload::Curve {
            curve_storage_index,
        }) = self.topology.elements.get(index).map(|e| &e.payload)
        else {
            return false;
        };
        let slot = *curve_storage_index;
        if slot < 0 {
            return false;
        }
        if let Some(c) = self.storage.curves.get_mut(slot as usize) {
            *c = value;
        }
        if let Some(flag) = self.storage.curves_value_set.get_mut(slot as usize) {
            *flag = true;
        }
        self.storage.changed_curve_indices.push(index as i32);
        true
    }

    /// Set a metadata value on an element, allocating per-element metadata storage on demand.
    pub fn set_metadata(
        &mut self,
        key: &FRigElementKey,
        name: impl Into<String>,
        value: FRigMetadataValue,
    ) -> bool {
        let Some(elem_idx) = self.index_of(key) else {
            return false;
        };
        if self.storage.element_metadata_index_lookup.len() <= elem_idx {
            self.storage
                .element_metadata_index_lookup
                .resize(elem_idx + 1, -1);
        }
        let meta_slot = if self.storage.element_metadata_index_lookup[elem_idx] < 0 {
            let slot = self.storage.metadata_storage.allocate(Default::default());
            self.storage.element_metadata_index_lookup[elem_idx] = slot as i32;
            slot
        } else {
            self.storage.element_metadata_index_lookup[elem_idx] as usize
        };
        let changed = self
            .storage
            .metadata_storage
            .get_mut(meta_slot)
            .is_some_and(|m| m.set(name, value));
        if changed {
            self.storage.metadata_version.increment(1);
        }
        changed
    }

    /// Read a metadata entry from an element if present.
    pub fn metadata(&self, key: &FRigElementKey, name: &str) -> Option<&FRigBaseMetadata> {
        let elem_idx = self.index_of(key)?;
        let meta_slot = *self.storage.element_metadata_index_lookup.get(elem_idx)?;
        if meta_slot < 0 {
            return None;
        }
        self.storage
            .metadata_storage
            .get(meta_slot as usize)
            .and_then(|m| m.get(name))
    }

    /// Capture a full FRigPose snapshot of all current transforms and curves.
    pub fn capture_pose(&mut self) -> FRigPose {
        let mut pose = FRigPose::default();
        pose.hierarchy_topology_version = self.topology.topology_version.version() as i32;
        let count = self.topology.elements.len();
        for i in 0..count {
            let key = self.topology.elements[i].base.key.clone();
            let cached = FCachedRigElement::new(key.clone(), &self.topology, true);
            let global = self.get_transform(i, ERigTransformType::CurrentGlobal);
            let local = self.get_transform(i, ERigTransformType::CurrentLocal);
            let curve_val = self.curve_value(i).unwrap_or(0.0);
            let active_parent = self
                .first_parent_index(i)
                .and_then(|p| self.topology.elements.get(p))
                .map_or_else(FRigElementKey::default, |e| e.base.key.clone());
            pose.elements.push(FRigPoseElement {
                index: cached,
                global_transform: global,
                local_transform: local,
                preferred_euler_angle: [0.0; 3],
                active_parent,
                curve_value: curve_val,
            });
        }
        pose.rebuild_index();
        pose
    }

    /// Reset current transforms back to initial transforms for all transform elements.
    pub fn reset_pose_to_initial(&mut self, type_mask: u8) {
        let count = self.topology.elements.len();
        for i in 0..count {
            let key = &self.topology.elements[i].base.key;
            if !key.is_type_of(type_mask) || !key.is_type_of(ERigElementType::TRANSFORM_TYPES_MASK)
            {
                continue;
            }
            let init_local = self.get_transform(i, ERigTransformType::InitialLocal);
            self.set_transform(i, init_local, ERigTransformType::CurrentLocal, false);
        }
    }
}
