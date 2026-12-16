use rig_vm::rig_vm_function_math_quaternion::FRigVMFunctionMathQuaternionOps;
use ue_core::transform::FQuat;

/// Legacy quaternion math rig units matching UE 6 Units/Deprecated/Math/RigUnit_Quaternion.
pub struct FRigUnitDeprecatedQuaternion;

impl FRigUnitDeprecatedQuaternion {
    /// Multiply two quaternions `a * b`.
    pub fn multiply(a: &FQuat, b: &FQuat) -> FQuat {
        FRigVMFunctionMathQuaternionOps::mul(*a, *b)
    }

    /// Return the inverse of unit quaternion `q`.
    pub fn inverse(q: &FQuat) -> FQuat {
        FRigVMFunctionMathQuaternionOps::inverse(*q)
    }

    /// Construct a quaternion from axis and angle in radians.
    pub fn from_axis_and_angle(axis: [f64; 3], angle_radians: f64) -> FQuat {
        FRigVMFunctionMathQuaternionOps::from_axis_and_angle(axis, angle_radians as f32, None)
    }

    /// Extract `(axis, angle_radians)` from quaternion `q`.
    pub fn to_axis_and_angle(q: &FQuat) -> ([f64; 3], f64) {
        let (axis, angle) = FRigVMFunctionMathQuaternionOps::to_axis_and_angle(*q);
        (axis, f64::from(angle))
    }

    /// Rotate 3D vector `v` by unit quaternion `q`.
    pub fn rotate_vector(q: &FQuat, v: [f64; 3]) -> [f64; 3] {
        FRigVMFunctionMathQuaternionOps::rotate_vector(*q, v)
    }
}
