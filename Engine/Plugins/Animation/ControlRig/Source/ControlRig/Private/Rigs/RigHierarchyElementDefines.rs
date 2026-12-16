use crate::rig_hierarchy_defines::ERigElementType;
use rig_vm::rig_vm_function_math_quaternion::{
    FRigVMRotator, euler_from_quat_order, quat_from_euler_order, quat_to_rotator,
};
use rig_vm::rig_vm_math_library::{self as math_lib, ERigVMEulerRotationOrder};
use ue_core::transform::{FQuat, FTransform};

/// Transform space/phase selector matching UE 6 ERigTransformType::Type bit layout.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(usize)]
pub enum ERigTransformType {
    InitialLocal = 0,
    CurrentLocal = 1,
    InitialGlobal = 2,
    #[default]
    CurrentGlobal = 3,
}

impl ERigTransformType {
    /// Swap Initial and Current while preserving Local vs Global.
    pub const fn swap_current_and_initial(self) -> Self {
        match self {
            Self::InitialLocal => Self::CurrentLocal,
            Self::CurrentLocal => Self::InitialLocal,
            Self::InitialGlobal => Self::CurrentGlobal,
            Self::CurrentGlobal => Self::InitialGlobal,
        }
    }

    /// Swap Local and Global while preserving Initial vs Current.
    pub const fn swap_local_and_global(self) -> Self {
        match self {
            Self::InitialLocal => Self::InitialGlobal,
            Self::InitialGlobal => Self::InitialLocal,
            Self::CurrentLocal => Self::CurrentGlobal,
            Self::CurrentGlobal => Self::CurrentLocal,
        }
    }

    /// Return true when this selector references a local-space transform.
    pub const fn is_local(self) -> bool {
        matches!(self, Self::InitialLocal | Self::CurrentLocal)
    }

    /// Return true when this selector references a global-space transform.
    pub const fn is_global(self) -> bool {
        !self.is_local()
    }

    /// Return true when this selector references an initial-pose transform.
    pub const fn is_initial(self) -> bool {
        matches!(self, Self::InitialLocal | Self::InitialGlobal)
    }

    /// Return true when this selector references a current-pose transform.
    pub const fn is_current(self) -> bool {
        !self.is_initial()
    }
}

/// Transform storage slot kind on an element matching UE 6 ERigTransformStorageType::Type.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(usize)]
pub enum ERigTransformStorageType {
    #[default]
    Pose = 0,
    Offset = 1,
    Shape = 2,
}

/// Compact transform encoding selector matching UE 6 FRigCompactTransform::ERepresentation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ERigCompactTransformRepresentation {
    FloatZeroIdentityOne = 0,
    FloatZeroIdentityUniform = 1,
    FloatZeroIdentityNonUniform = 2,
    FloatZeroQuatOne = 3,
    FloatZeroQuatUniform = 4,
    FloatZeroQuatNonUniform = 5,
    FloatPositionIdentityOne = 6,
    FloatPositionIdentityUniform = 7,
    FloatPositionIdentityNonUniform = 8,
    FloatPositionQuatOne = 9,
    FloatPositionQuatUniform = 10,
    FloatPositionQuatNonUniform = 11,
    DoubleComplete = 12,
}

/// Classify a transform into its minimal lossless compact representation.
pub fn classify_compact_transform(transform: &FTransform) -> ERigCompactTransformRepresentation {
    let eps = 1.0e-5;
    let zero_pos = transform.translation.iter().all(|v| v.abs() < eps);
    let id_rot = transform.rotation.0[0].abs() < eps
        && transform.rotation.0[1].abs() < eps
        && transform.rotation.0[2].abs() < eps
        && (transform.rotation.0[3].abs() - 1.0).abs() < eps;
    let one_scale = transform.scale.iter().all(|v| (*v - 1.0).abs() < eps);
    let uniform_scale = !one_scale
        && (transform.scale[0] - transform.scale[1]).abs() < eps
        && (transform.scale[1] - transform.scale[2]).abs() < eps;
    let scale_tier = if one_scale {
        0u8
    } else if uniform_scale {
        1u8
    } else {
        2u8
    };
    let code = (if zero_pos { 0 } else { 6 }) + (if id_rot { 0 } else { 3 }) + scale_tier;
    match code {
        0 => ERigCompactTransformRepresentation::FloatZeroIdentityOne,
        1 => ERigCompactTransformRepresentation::FloatZeroIdentityUniform,
        2 => ERigCompactTransformRepresentation::FloatZeroIdentityNonUniform,
        3 => ERigCompactTransformRepresentation::FloatZeroQuatOne,
        4 => ERigCompactTransformRepresentation::FloatZeroQuatUniform,
        5 => ERigCompactTransformRepresentation::FloatZeroQuatNonUniform,
        6 => ERigCompactTransformRepresentation::FloatPositionIdentityOne,
        7 => ERigCompactTransformRepresentation::FloatPositionIdentityUniform,
        8 => ERigCompactTransformRepresentation::FloatPositionIdentityNonUniform,
        9 => ERigCompactTransformRepresentation::FloatPositionQuatOne,
        10 => ERigCompactTransformRepresentation::FloatPositionQuatUniform,
        11 => ERigCompactTransformRepresentation::FloatPositionQuatNonUniform,
        _ => ERigCompactTransformRepresentation::DoubleComplete,
    }
}

/// Indexed transform storage slot handle matching UE 6 FRigComputedTransform.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FRigComputedTransform {
    pub storage_index: i32,
}

impl Default for FRigComputedTransform {
    /// Initialize an unassigned storage slot (`-1`).
    fn default() -> Self {
        Self { storage_index: -1 }
    }
}

impl FRigComputedTransform {
    /// Compare two transforms with UE 6's default tolerance (`0.0001`).
    pub fn transforms_nearly_equal(a: &FTransform, b: &FTransform, tolerance: f64) -> bool {
        let pos_ok = (0..3).all(|i| (a.translation[i] - b.translation[i]).abs() <= tolerance);
        let scl_ok = (0..3).all(|i| (a.scale[i] - b.scale[i]).abs() <= tolerance);
        let dot = a.rotation.0[0] * b.rotation.0[0]
            + a.rotation.0[1] * b.rotation.0[1]
            + a.rotation.0[2] * b.rotation.0[2]
            + a.rotation.0[3] * b.rotation.0[3];
        let rot_ok = (1.0 - dot.abs()) <= tolerance;
        pos_ok && rot_ok && scl_ok
    }
}

/// Indexed dirty-flag storage slot handle matching UE 6 FRigTransformDirtyState.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FRigTransformDirtyState {
    pub storage_index: i32,
}

impl Default for FRigTransformDirtyState {
    /// Initialize an unassigned dirty-flag slot (`-1`).
    fn default() -> Self {
        Self { storage_index: -1 }
    }
}

/// Four-slot transform handle array indexed by ERigTransformType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigCurrentAndInitialTransform {
    pub indices: [i32; 4],
}

impl FRigCurrentAndInitialTransform {
    /// Construct from four storage indices in ERigTransformType order.
    pub const fn from_indices(indices: [i32; 4]) -> Self {
        Self { indices }
    }

    /// Return the storage index for `transform_type`.
    pub const fn index(&self, transform_type: ERigTransformType) -> i32 {
        self.indices[transform_type as usize]
    }
}

/// Four-slot dirty-state handle array indexed by ERigTransformType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigCurrentAndInitialDirtyState {
    pub indices: [i32; 4],
}

impl FRigCurrentAndInitialDirtyState {
    /// Construct from four dirty-state storage indices in ERigTransformType order.
    pub const fn from_indices(indices: [i32; 4]) -> Self {
        Self { indices }
    }

    /// Return the dirty-flag storage index for `transform_type`.
    pub const fn index(&self, transform_type: ERigTransformType) -> i32 {
        self.indices[transform_type as usize]
    }
}

/// Preferred Euler angle storage preserving rotation order and winding matching UE 6 FRigPreferredEulerAngles.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FRigPreferredEulerAngles {
    pub rotation_order: ERigVMEulerRotationOrder,
    pub current: [f64; 3],
    pub initial: [f64; 3],
}

impl Default for FRigPreferredEulerAngles {
    /// Default to UE 6's YZX rotation order and zero angles.
    fn default() -> Self {
        Self {
            rotation_order: ERigVMEulerRotationOrder::Yzx,
            current: [0.0; 3],
            initial: [0.0; 3],
        }
    }
}

impl FRigPreferredEulerAngles {
    /// Reset both current and initial angles to zero.
    pub fn reset(&mut self) {
        self.current = [0.0; 3];
        self.initial = [0.0; 3];
    }

    /// Return current or initial Euler angles in degrees.
    pub const fn get(&self, initial: bool) -> [f64; 3] {
        if initial { self.initial } else { self.current }
    }

    /// Convert a quaternion to an FRotator using this struct's rotation order.
    pub fn rotator_from_quat(&self, q: FQuat) -> FRigVMRotator {
        let euler = euler_from_quat_order(q, self.rotation_order);
        FRigVMRotator::new(euler[1], euler[2], euler[0])
    }

    /// Convert an FRotator to a quaternion using this struct's rotation order.
    pub fn quat_from_rotator(&self, rot: FRigVMRotator) -> FQuat {
        quat_from_euler_order([rot.roll, rot.pitch, rot.yaw], self.rotation_order)
    }

    /// Update stored angles with optional shortest-path flip fixing.
    pub fn set_angles(&mut self, value: [f64; 3], initial: bool, fix_euler_flips: bool) {
        let slot = if initial {
            &mut self.initial
        } else {
            &mut self.current
        };
        if fix_euler_flips {
            for i in 0..3 {
                let delta = math_lib::unwind_degrees(value[i] - slot[i]);
                slot[i] += delta;
            }
        } else {
            *slot = value;
        }
    }

    /// Return current or initial angles as an FRotator.
    pub fn rotator(&self, initial: bool) -> FRigVMRotator {
        let e = self.get(initial);
        quat_to_rotator(quat_from_euler_order(e, self.rotation_order))
    }
}

/// Per-component blend weight matching UE 6 FRigElementWeight.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FRigElementWeight {
    pub location: f32,
    pub rotation: f32,
    pub scale: f32,
}

impl Default for FRigElementWeight {
    /// Default all location, rotation, and scale weights to 1.0.
    fn default() -> Self {
        Self {
            location: 1.0,
            rotation: 1.0,
            scale: 1.0,
        }
    }
}

impl FRigElementWeight {
    /// Return true when all three weight components are nearly zero.
    pub fn is_almost_zero(&self) -> bool {
        self.location.abs() < 1.0e-4 && self.rotation.abs() < 1.0e-4 && self.scale.abs() < 1.0e-4
    }
}

/// Parent constraint entry for multi-parent elements matching UE 6 FRigElementParentConstraintData.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FRigElementParentConstraintData {
    pub parent_element_index: i32,
    pub parent_element_type: ERigElementType,
    pub initial_weight: FRigElementWeight,
    pub weight: FRigElementWeight,
    pub display_label: String,
}
