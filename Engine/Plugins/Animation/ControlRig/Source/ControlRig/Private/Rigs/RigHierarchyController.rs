use crate::rig_hierarchy::URigHierarchy;
use crate::rig_hierarchy_defines as defs;
use crate::rig_hierarchy_defines::{
    ERigBoneType, ERigElementType, FRigControlValue, FRigElementKey,
};
use crate::rig_hierarchy_element_defines::{
    ERigTransformType, FRigCurrentAndInitialDirtyState, FRigCurrentAndInitialTransform,
    FRigElementParentConstraintData, FRigPreferredEulerAngles,
};
use crate::rig_hierarchy_elements as elems;
use crate::rig_hierarchy_elements::{
    FRigBaseElement, FRigBaseElementData, FRigElementPayload, FRigTransformElementData,
};
use rig_vm::rig_vm_variant::FRigVMLinearColor;
use ue_core::transform::FTransform;

/// Controller mutating a URigHierarchy with notifications and undo metadata matching UE 6 URigHierarchyController.
#[derive(Debug, Clone)]
pub struct URigHierarchyController {
    pub report_warnings_and_errors: bool,
    pub suspend_all_notifications: bool,
    pub suspend_selection_notifications: bool,
    pub suspend_parent_cycle_check: bool,
    pub current_instruction_index: i32,
}

impl Default for URigHierarchyController {
    /// Construct a hierarchy controller with standard notification settings.
    fn default() -> Self {
        Self {
            report_warnings_and_errors: true,
            suspend_all_notifications: false,
            suspend_selection_notifications: false,
            suspend_parent_cycle_check: false,
            current_instruction_index: -1,
        }
    }
}

impl URigHierarchyController {
    /// Allocate 4 synchronized transform/dirty slots initialized for an element.
    fn allocate_pose_slots(
        hierarchy: &mut URigHierarchy,
        transform: FTransform,
        in_global: bool,
    ) -> FRigTransformElementData {
        let slots = hierarchy.storage.allocate_transforms(4, transform, false);
        let indices = [slots[0], slots[1], slots[2], slots[3]];
        if in_global {
            if let Some(d) = hierarchy
                .storage
                .transforms_dirty
                .get_mut(slots[0] as usize)
            {
                *d = true;
            }
            if let Some(d) = hierarchy
                .storage
                .transforms_dirty
                .get_mut(slots[1] as usize)
            {
                *d = true;
            }
        } else {
            if let Some(d) = hierarchy
                .storage
                .transforms_dirty
                .get_mut(slots[2] as usize)
            {
                *d = true;
            }
            if let Some(d) = hierarchy
                .storage
                .transforms_dirty
                .get_mut(slots[3] as usize)
            {
                *d = true;
            }
        }
        FRigTransformElementData {
            pose: FRigCurrentAndInitialTransform::from_indices(indices),
            pose_dirty: FRigCurrentAndInitialDirtyState::from_indices(indices),
        }
    }

    /// Generate a unique element name within `hierarchy` for `element_type`.
    fn make_unique_name(
        hierarchy: &URigHierarchy,
        desired_name: &str,
        element_type: ERigElementType,
    ) -> String {
        let base = if desired_name.is_empty() {
            element_type.as_str()
        } else {
            desired_name
        };
        let first = FRigElementKey::new(base, element_type);
        if hierarchy.index_of(&first).is_none() {
            return base.to_string();
        }
        let mut suffix = 1u32;
        loop {
            let candidate = format!("{base}_{suffix}");
            if hierarchy
                .index_of(&FRigElementKey::new(&candidate, element_type))
                .is_none()
            {
                return candidate;
            }
            suffix += 1;
        }
    }

    /// Emit a hierarchy notification when notifications are not suspended.
    fn notify(
        &self,
        hierarchy: &mut URigHierarchy,
        notification: defs::ERigHierarchyNotification,
        key: FRigElementKey,
    ) {
        if self.suspend_all_notifications {
            return;
        }
        if self.suspend_selection_notifications
            && matches!(
                notification,
                defs::ERigHierarchyNotification::ElementSelected
                    | defs::ERigHierarchyNotification::ElementDeselected
            )
        {
            return;
        }
        hierarchy.notifications.push((
            notification,
            defs::FRigNotificationSubject {
                element_key: key,
                ..defs::FRigNotificationSubject::default()
            },
        ));
    }

    /// Add a bone element to `hierarchy` and return its assigned key.
    pub fn add_bone(
        &self,
        hierarchy: &mut URigHierarchy,
        name: &str,
        parent: Option<&FRigElementKey>,
        transform: FTransform,
        transform_in_global: bool,
        bone_type: ERigBoneType,
    ) -> FRigElementKey {
        let unique = Self::make_unique_name(hierarchy, name, ERigElementType::Bone);
        let key = FRigElementKey::new(unique, ERigElementType::Bone);
        let parent_index = parent.and_then(|p| hierarchy.index_of(p));
        let xf = Self::allocate_pose_slots(hierarchy, transform, transform_in_global);
        let elem = FRigBaseElement {
            base: FRigBaseElementData {
                key: key.clone(),
                created_at_instruction_index: self.current_instruction_index,
                ..FRigBaseElementData::default()
            },
            payload: FRigElementPayload::Bone {
                transform: xf,
                parent_index,
                bone_type,
            },
        };
        let idx = hierarchy.topology.add_element(elem);
        hierarchy.storage.add_selected_data(idx, false);
        hierarchy.storage.add_metadata_index_data(idx);
        self.notify(
            hierarchy,
            defs::ERigHierarchyNotification::ElementAdded,
            key.clone(),
        );
        key
    }

    /// Add a null/space element to `hierarchy` and return its assigned key.
    pub fn add_null(
        &self,
        hierarchy: &mut URigHierarchy,
        name: &str,
        parent: Option<&FRigElementKey>,
        transform: FTransform,
        transform_in_global: bool,
    ) -> FRigElementKey {
        let unique = Self::make_unique_name(hierarchy, name, ERigElementType::Null);
        let key = FRigElementKey::new(unique, ERigElementType::Null);
        let parent_constraints_index = parent.and_then(|p| {
            let pidx = hierarchy.index_of(p)?;
            Some(hierarchy.storage.parent_constraints.allocate(vec![
                FRigElementParentConstraintData {
                    parent_element_index: pidx as i32,
                    parent_element_type: p.element_type,
                    ..FRigElementParentConstraintData::default()
                },
            ]))
        });
        let xf = Self::allocate_pose_slots(hierarchy, transform, transform_in_global);
        let elem = FRigBaseElement {
            base: FRigBaseElementData {
                key: key.clone(),
                created_at_instruction_index: self.current_instruction_index,
                ..FRigBaseElementData::default()
            },
            payload: FRigElementPayload::Null {
                transform: xf,
                parent_constraints_index,
            },
        };
        let idx = hierarchy.topology.add_element(elem);
        hierarchy.storage.add_selected_data(idx, false);
        hierarchy.storage.add_metadata_index_data(idx);
        self.notify(
            hierarchy,
            defs::ERigHierarchyNotification::ElementAdded,
            key.clone(),
        );
        key
    }

    /// Add a control element with settings, initial value, offset, and shape transforms.
    #[allow(clippy::too_many_arguments)]
    pub fn add_control(
        &self,
        hierarchy: &mut URigHierarchy,
        name: &str,
        parent: Option<&FRigElementKey>,
        settings: elems::FRigControlSettings,
        value: FRigControlValue,
        offset_transform: FTransform,
        shape_transform: FTransform,
    ) -> FRigElementKey {
        let unique = Self::make_unique_name(hierarchy, name, ERigElementType::Control);
        let key = FRigElementKey::new(unique, ERigElementType::Control);
        let parent_constraints_index = parent.and_then(|p| {
            let pidx = hierarchy.index_of(p)?;
            Some(hierarchy.storage.parent_constraints.allocate(vec![
                FRigElementParentConstraintData {
                    parent_element_index: pidx as i32,
                    parent_element_type: p.element_type,
                    ..FRigElementParentConstraintData::default()
                },
            ]))
        });
        let initial_local = value.get_as_transform(settings.control_type, settings.primary_axis);
        let pose = Self::allocate_pose_slots(hierarchy, initial_local, false);
        let offset = Self::allocate_pose_slots(hierarchy, offset_transform, false);
        let shape = Self::allocate_pose_slots(hierarchy, shape_transform, false);
        let elem = FRigBaseElement {
            base: FRigBaseElementData {
                key: key.clone(),
                created_at_instruction_index: self.current_instruction_index,
                ..FRigBaseElementData::default()
            },
            payload: FRigElementPayload::Control {
                transform: pose,
                offset: offset.pose,
                offset_dirty: offset.pose_dirty,
                shape: shape.pose,
                shape_dirty: shape.pose_dirty,
                parent_constraints_index,
                settings: Box::new(settings),
                preferred_euler_angles: FRigPreferredEulerAngles::default(),
            },
        };
        let idx = hierarchy.topology.add_element(elem);
        hierarchy.storage.add_selected_data(idx, false);
        hierarchy.storage.add_metadata_index_data(idx);
        self.notify(
            hierarchy,
            defs::ERigHierarchyNotification::ElementAdded,
            key.clone(),
        );
        key
    }

    /// Add a curve element with an initial float value.
    pub fn add_curve(
        &self,
        hierarchy: &mut URigHierarchy,
        name: &str,
        value: f32,
    ) -> FRigElementKey {
        let unique = Self::make_unique_name(hierarchy, name, ERigElementType::Curve);
        let key = FRigElementKey::new(unique, ERigElementType::Curve);
        let curve_slot = hierarchy.storage.allocate_curve(value);
        let elem = FRigBaseElement {
            base: FRigBaseElementData {
                key: key.clone(),
                created_at_instruction_index: self.current_instruction_index,
                ..FRigBaseElementData::default()
            },
            payload: FRigElementPayload::Curve {
                curve_storage_index: curve_slot as i32,
            },
        };
        let idx = hierarchy.topology.add_element(elem);
        hierarchy.storage.add_selected_data(idx, false);
        hierarchy.storage.add_metadata_index_data(idx);
        self.notify(
            hierarchy,
            defs::ERigHierarchyNotification::ElementAdded,
            key.clone(),
        );
        key
    }

    /// Add a connector element with the provided settings.
    pub fn add_connector(
        &self,
        hierarchy: &mut URigHierarchy,
        name: &str,
        settings: elems::FRigConnectorSettings,
    ) -> FRigElementKey {
        let unique = Self::make_unique_name(hierarchy, name, ERigElementType::Connector);
        let key = FRigElementKey::new(unique, ERigElementType::Connector);
        let elem = FRigBaseElement {
            base: FRigBaseElementData {
                key: key.clone(),
                created_at_instruction_index: self.current_instruction_index,
                ..FRigBaseElementData::default()
            },
            payload: FRigElementPayload::Connector { settings },
        };
        let idx = hierarchy.topology.add_element(elem);
        hierarchy.storage.add_selected_data(idx, false);
        hierarchy.storage.add_metadata_index_data(idx);
        self.notify(
            hierarchy,
            defs::ERigHierarchyNotification::ElementAdded,
            key.clone(),
        );
        key
    }

    /// Add a socket element attached to an optional parent.
    #[allow(clippy::too_many_arguments)]
    pub fn add_socket(
        &self,
        hierarchy: &mut URigHierarchy,
        name: &str,
        parent: Option<&FRigElementKey>,
        transform: FTransform,
        transform_in_global: bool,
        color: FRigVMLinearColor,
        description: impl Into<String>,
    ) -> FRigElementKey {
        let unique = Self::make_unique_name(hierarchy, name, ERigElementType::Socket);
        let key = FRigElementKey::new(unique, ERigElementType::Socket);
        let parent_index = parent.and_then(|p| hierarchy.index_of(p));
        let xf = Self::allocate_pose_slots(hierarchy, transform, transform_in_global);
        let elem = FRigBaseElement {
            base: FRigBaseElementData {
                key: key.clone(),
                created_at_instruction_index: self.current_instruction_index,
                ..FRigBaseElementData::default()
            },
            payload: FRigElementPayload::Socket {
                transform: xf,
                parent_index,
                color,
                description: description.into(),
            },
        };
        let idx = hierarchy.topology.add_element(elem);
        hierarchy.storage.add_selected_data(idx, false);
        hierarchy.storage.add_metadata_index_data(idx);
        self.notify(
            hierarchy,
            defs::ERigHierarchyNotification::ElementAdded,
            key.clone(),
        );
        key
    }

    /// Select or deselect an element in `hierarchy`, optionally clearing existing selection first.
    pub fn select_element(
        &self,
        hierarchy: &mut URigHierarchy,
        key: &FRigElementKey,
        select: bool,
        clear_selection: bool,
    ) -> bool {
        if clear_selection {
            hierarchy.storage.clear_all_selections();
        }
        let Some(idx) = hierarchy.index_of(key) else {
            return false;
        };
        hierarchy.storage.set_element_selected(idx, select);
        let notif = if select {
            defs::ERigHierarchyNotification::ElementSelected
        } else {
            defs::ERigHierarchyNotification::ElementDeselected
        };
        self.notify(hierarchy, notif, key.clone());
        true
    }

    /// Replace the current selection with `keys`.
    pub fn set_selection(&self, hierarchy: &mut URigHierarchy, keys: &[FRigElementKey]) {
        hierarchy.storage.clear_all_selections();
        for key in keys {
            self.select_element(hierarchy, key, true, false);
        }
    }

    /// Reparent a single-parent element while preserving its current global transform.
    pub fn set_parent(
        &self,
        hierarchy: &mut URigHierarchy,
        child: &FRigElementKey,
        new_parent: Option<&FRigElementKey>,
        maintain_global_transform: bool,
    ) -> bool {
        let Some(child_idx) = hierarchy.index_of(child) else {
            return false;
        };
        let new_parent_idx = new_parent.and_then(|p| hierarchy.index_of(p));
        if new_parent_idx == Some(child_idx) {
            return false;
        }
        let prev_global = if maintain_global_transform {
            Some(hierarchy.get_transform(child_idx, ERigTransformType::CurrentGlobal))
        } else {
            None
        };
        if let Some(elem) = hierarchy.topology.elements.get_mut(child_idx) {
            match &mut elem.payload {
                FRigElementPayload::Bone { parent_index, .. }
                | FRigElementPayload::Reference { parent_index, .. }
                | FRigElementPayload::Socket { parent_index, .. } => {
                    *parent_index = new_parent_idx;
                }
                _ => return false,
            }
        }
        if let Some(g) = prev_global {
            hierarchy.set_transform(child_idx, g, ERigTransformType::CurrentGlobal, true);
        }
        hierarchy.topology.topology_version.increment(1);
        self.notify(
            hierarchy,
            defs::ERigHierarchyNotification::ParentChanged,
            child.clone(),
        );
        true
    }
}
