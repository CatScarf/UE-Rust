use rig_vm::rig_vm_function_math_quaternion::FRigVMFunctionMathQuaternionOps;
use rig_vm::rig_vm_math_library::{self as math_lib, ERigVMEulerRotationOrder};
use ue_core::transform::{FQuat, FTransform};

/// Legacy math conversion helpers matching UE 6 Units/Deprecated/Math/RigUnit_Converter.
pub struct FRigUnitDeprecatedConverter;

impl FRigUnitDeprecatedConverter {
    /// Convert Euler degrees `(x, y, z)` in `order` to a unit quaternion.
    pub fn convert_euler_to_quaternion(
        euler_degrees: [f64; 3],
        order: ERigVMEulerRotationOrder,
    ) -> FQuat {
        FRigVMFunctionMathQuaternionOps::from_euler(euler_degrees, order)
    }

    /// Convert a unit quaternion into Euler degrees in `order`.
    pub fn convert_quaternion_to_euler(quat: &FQuat, order: ERigVMEulerRotationOrder) -> [f64; 3] {
        FRigVMFunctionMathQuaternionOps::to_euler(*quat, order)
    }

    /// Convert a rotation-only quaternion into an FTransform at origin with unit scale.
    pub fn convert_rotation_to_transform(quat: FQuat) -> FTransform {
        FTransform {
            rotation: quat,
            translation: [0.0; 3],
            scale: [1.0; 3],
        }
    }

    /// Convert degrees to radians.
    pub fn degrees_to_radians(degrees: f64) -> f64 {
        degrees.to_radians()
    }

    /// Convert radians to degrees.
    pub fn radians_to_degrees(radians: f64) -> f64 {
        radians.to_degrees()
    }

    /// Normalize a 3D vector, returning `[0, 0, 0]` for near-zero input.
    pub fn safe_normalize(v: [f64; 3]) -> [f64; 3] {
        math_lib::vec3_safe_normal(v)
    }
}
