use rig_vm::rig_vm_function_math_transform::FRigVMFunctionMathTransformOps;
use ue_core::transform::FTransform;

/// Legacy transform math rig units matching UE 6 Units/Deprecated/Math/RigUnit_Transform.
pub struct FRigUnitDeprecatedTransform;

impl FRigUnitDeprecatedTransform {
    /// Compose transforms `a * b`.
    pub fn multiply(a: &FTransform, b: &FTransform) -> FTransform {
        FRigVMFunctionMathTransformOps::mul(a, b)
    }

    /// Compute `global` relative to `parent`.
    pub fn get_relative(global: &FTransform, parent: &FTransform) -> FTransform {
        FRigVMFunctionMathTransformOps::make_relative(global, parent)
    }

    /// Invert transform `t`.
    pub fn inverse(t: &FTransform) -> FTransform {
        FRigVMFunctionMathTransformOps::inverse(t)
    }
}
