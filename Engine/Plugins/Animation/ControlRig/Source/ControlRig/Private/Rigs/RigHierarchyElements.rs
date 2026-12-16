use crate::rig_hierarchy_defines as defs;
use crate::rig_hierarchy_defines::{ERigBoneType, FRigControlValue, FRigElementKey};
use crate::rig_hierarchy_element_defines::{
    ERigTransformStorageType, ERigTransformType, FRigCurrentAndInitialDirtyState,
    FRigCurrentAndInitialTransform, FRigPreferredEulerAngles,
};
use rig_vm::rig_vm_variant::FRigVMLinearColor;

/// Base metadata common to every hierarchy element matching UE 6 FRigBaseElement.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigBaseElementData {
    pub key: FRigElementKey,
    pub index: i32,
    pub sub_index: i32,
    pub created_at_instruction_index: i32,
    pub spawn_index: i32,
    pub spawn_key_index: i32,
    pub component_indices: Vec<usize>,
}

impl Default for FRigBaseElementData {
    /// Construct unassigned element metadata.
    fn default() -> Self {
        Self {
            key: FRigElementKey::default(),
            index: -1,
            sub_index: -1,
            created_at_instruction_index: -1,
            spawn_index: -1,
            spawn_key_index: -1,
            component_indices: Vec::new(),
        }
    }
}

/// Transform storage handles shared by all spatial elements matching UE 6 FRigTransformElement.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FRigTransformElementData {
    pub pose: FRigCurrentAndInitialTransform,
    pub pose_dirty: FRigCurrentAndInitialDirtyState,
}

/// Control configuration matching UE 6 FRigControlSettings.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigControlSettings {
    pub animation_type: defs::ERigControlAnimationType,
    pub control_type: defs::ERigControlType,
    pub display_name: String,
    pub primary_axis: defs::ERigControlAxis,
    pub is_curve: bool,
    pub limit_enabled: Vec<defs::FRigControlLimitEnabled>,
    pub draw_limits: bool,
    pub minimum_value: FRigControlValue,
    pub maximum_value: FRigControlValue,
    pub shape_visible: bool,
    pub shape_visibility: defs::ERigControlVisibility,
    pub shape_name: String,
    pub shape_color: FRigVMLinearColor,
    pub is_transient_control: bool,
    pub group_with_parent_control: bool,
    pub restrict_space_switching: bool,
    pub layered_combine_mode: defs::ERigControlLayeredCombineMode,
}

impl Default for FRigControlSettings {
    /// Initialize default control settings matching UE 6 FRigControlSettings.
    fn default() -> Self {
        Self {
            animation_type: defs::ERigControlAnimationType::AnimationControl,
            control_type: defs::ERigControlType::EulerTransform,
            display_name: String::new(),
            primary_axis: defs::ERigControlAxis::X,
            is_curve: false,
            limit_enabled: Vec::new(),
            draw_limits: true,
            minimum_value: FRigControlValue::default(),
            maximum_value: FRigControlValue::default(),
            shape_visible: true,
            shape_visibility: defs::ERigControlVisibility::UserDefined,
            shape_name: "Default".to_string(),
            shape_color: FRigVMLinearColor::new(1.0, 0.0, 0.0, 1.0),
            is_transient_control: false,
            group_with_parent_control: false,
            restrict_space_switching: false,
            layered_combine_mode: defs::ERigControlLayeredCombineMode::Default,
        }
    }
}

/// Connector cardinality/settings matching UE 6 FRigConnectorSettings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FRigConnectorSettings {
    pub description: String,
    pub is_primary: bool,
    pub is_optional: bool,
    pub is_array: bool,
    pub post_script: bool,
}

impl Default for FRigConnectorSettings {
    /// Initialize a required non-array primary connector.
    fn default() -> Self {
        Self {
            description: String::new(),
            is_primary: true,
            is_optional: false,
            is_array: false,
            post_script: false,
        }
    }
}

/// Concrete hierarchy element payload using static enum dispatch matching UE 6 element subclasses.
#[derive(Debug, Clone, PartialEq)]
pub enum FRigElementPayload {
    Bone {
        transform: FRigTransformElementData,
        parent_index: Option<usize>,
        bone_type: ERigBoneType,
    },
    Null {
        transform: FRigTransformElementData,
        parent_constraints_index: Option<usize>,
    },
    Control {
        transform: FRigTransformElementData,
        offset: FRigCurrentAndInitialTransform,
        offset_dirty: FRigCurrentAndInitialDirtyState,
        shape: FRigCurrentAndInitialTransform,
        shape_dirty: FRigCurrentAndInitialDirtyState,
        parent_constraints_index: Option<usize>,
        settings: Box<FRigControlSettings>,
        preferred_euler_angles: FRigPreferredEulerAngles,
    },
    Curve {
        curve_storage_index: i32,
    },
    Reference {
        transform: FRigTransformElementData,
        parent_index: Option<usize>,
    },
    Connector {
        settings: FRigConnectorSettings,
    },
    Socket {
        transform: FRigTransformElementData,
        parent_index: Option<usize>,
        color: FRigVMLinearColor,
        description: String,
    },
}

/// Unified hierarchy element matching UE 6 FRigBaseElement and its seven concrete subclasses.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigBaseElement {
    pub base: FRigBaseElementData,
    pub payload: FRigElementPayload,
}

impl FRigBaseElement {
    /// Return the element's key.
    pub fn key(&self) -> &FRigElementKey {
        &self.base.key
    }

    /// Return the element's display name (control override or base name).
    pub fn display_name(&self) -> &str {
        if let FRigElementPayload::Control { settings, .. } = &self.payload
            && !settings.display_name.is_empty()
        {
            return &settings.display_name;
        }
        &self.base.key.name
    }

    /// Return true when this element was created procedurally during construction.
    pub fn is_procedural(&self) -> bool {
        self.base.created_at_instruction_index >= 0
    }

    /// Return true when this element is a transient control excluded from non-transient hashes.
    pub fn is_transient_control(&self) -> bool {
        matches!(
            &self.payload,
            FRigElementPayload::Control { settings, .. } if settings.is_transient_control
        )
    }

    /// Resolve a transform storage index for `(storage_type, transform_type)` if applicable.
    pub fn transform_storage_index(
        &self,
        storage_type: ERigTransformStorageType,
        transform_type: ERigTransformType,
    ) -> Option<i32> {
        let idx = match (&self.payload, storage_type) {
            (
                FRigElementPayload::Bone { transform, .. }
                | FRigElementPayload::Null { transform, .. }
                | FRigElementPayload::Reference { transform, .. }
                | FRigElementPayload::Socket { transform, .. },
                ERigTransformStorageType::Pose,
            ) => transform.pose.index(transform_type),
            (FRigElementPayload::Control { transform, .. }, ERigTransformStorageType::Pose) => {
                transform.pose.index(transform_type)
            }
            (FRigElementPayload::Control { offset, .. }, ERigTransformStorageType::Offset) => {
                offset.index(transform_type)
            }
            (FRigElementPayload::Control { shape, .. }, ERigTransformStorageType::Shape) => {
                shape.index(transform_type)
            }
            _ => return None,
        };
        (idx >= 0).then_some(idx)
    }

    /// Return the single parent index for single-parent element types.
    pub fn single_parent_index(&self) -> Option<usize> {
        match &self.payload {
            FRigElementPayload::Bone { parent_index, .. }
            | FRigElementPayload::Reference { parent_index, .. }
            | FRigElementPayload::Socket { parent_index, .. } => *parent_index,
            _ => None,
        }
    }
}
