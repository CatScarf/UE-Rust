use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use rig_vm::rig_vm_function_math_quaternion::FRigVMFunctionMathQuaternionOps;
use rig_vm::rig_vm_function_math_transform::FRigVMFunctionMathTransformOps;
use ue_core::transform::{FQuat, FTransform};

/// Converts a rig-space transform into world space matching UE 6 FRigUnit_ToWorldSpace_Transform.
#[derive(Debug, Clone)]
pub struct FRigUnitToWorldSpaceTransform {
    pub value: FTransform,
    pub world: FTransform,
}

impl Default for FRigUnitToWorldSpaceTransform {
    /// Initialize with identity transforms.
    fn default() -> Self {
        Self {
            value: FTransform::identity(),
            world: FTransform::identity(),
        }
    }
}

impl FRigUnit for FRigUnitToWorldSpaceTransform {
    /// Multiply `value` by `context.to_world_space_transform`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        self.world =
            FRigVMFunctionMathTransformOps::mul(&self.value, &context.to_world_space_transform);
    }
}

/// Converts a world-space transform into rig space matching UE 6 FRigUnit_ToRigSpace_Transform.
#[derive(Debug, Clone)]
pub struct FRigUnitToRigSpaceTransform {
    pub value: FTransform,
    pub global: FTransform,
}

impl Default for FRigUnitToRigSpaceTransform {
    /// Initialize with identity transforms.
    fn default() -> Self {
        Self {
            value: FTransform::identity(),
            global: FTransform::identity(),
        }
    }
}

impl FRigUnit for FRigUnitToRigSpaceTransform {
    /// Compute `value` relative to `context.to_world_space_transform`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        self.global = FRigVMFunctionMathTransformOps::make_relative(
            &self.value,
            &context.to_world_space_transform,
        );
    }
}

/// Converts a rig-space 3D location into world space matching UE 6 FRigUnit_ToWorldSpace_Location.
#[derive(Debug, Default, Clone)]
pub struct FRigUnitToWorldSpaceLocation {
    pub value: [f64; 3],
    pub world: [f64; 3],
}

impl FRigUnit for FRigUnitToWorldSpaceLocation {
    /// Transform position `value` by `context.to_world_space_transform`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let xf = &context.to_world_space_transform;
        let scaled = [
            self.value[0] * xf.scale[0],
            self.value[1] * xf.scale[1],
            self.value[2] * xf.scale[2],
        ];
        let rotated = FRigVMFunctionMathQuaternionOps::rotate_vector(xf.rotation, scaled);
        self.world = [
            rotated[0] + xf.translation[0],
            rotated[1] + xf.translation[1],
            rotated[2] + xf.translation[2],
        ];
    }
}

/// Converts a rig-space rotation quaternion into world space matching UE 6 FRigUnit_ToWorldSpace_Rotation.
#[derive(Debug, Clone)]
pub struct FRigUnitToWorldSpaceRotation {
    pub value: FQuat,
    pub world: FQuat,
}

impl Default for FRigUnitToWorldSpaceRotation {
    /// Initialize with identity quaternions.
    fn default() -> Self {
        let id = FQuat([0.0, 0.0, 0.0, 1.0]);
        Self {
            value: id,
            world: id,
        }
    }
}

impl FRigUnit for FRigUnitToWorldSpaceRotation {
    /// Multiply `context.to_world_space_transform.rotation * value`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        self.world = FRigVMFunctionMathQuaternionOps::mul(
            context.to_world_space_transform.rotation,
            self.value,
        );
    }
}
