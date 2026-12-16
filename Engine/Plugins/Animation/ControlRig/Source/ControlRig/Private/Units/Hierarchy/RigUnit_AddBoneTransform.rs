use crate::rig_hierarchy_cache::FCachedRigElement;
use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use rig_vm::rig_vm_function_math_transform::FRigVMFunctionMathTransformOps;
use ue_core::transform::FTransform;

/// Adds a delta transform to a bone matching UE 6 FRigUnit_AddBoneTransform.
#[derive(Debug, Clone)]
pub struct FRigUnitAddBoneTransform {
    pub bone: String,
    pub transform: FTransform,
    pub weight: f32,
    pub post_multiply: bool,
    pub propagate_to_children: bool,
    pub cached_bone: FCachedRigElement,
}

impl Default for FRigUnitAddBoneTransform {
    /// Initialize with identity delta, unit weight, and child propagation disabled.
    fn default() -> Self {
        Self {
            bone: String::new(),
            transform: FTransform::identity(),
            weight: 1.0,
            post_multiply: false,
            propagate_to_children: false,
            cached_bone: FCachedRigElement::default(),
        }
    }
}

impl FRigUnit for FRigUnitAddBoneTransform {
    /// Multiply `transform` onto `bone`'s current global transform (pre or post).
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        if self.weight <= 1.0e-6 {
            return;
        }
        let key = FRigElementKey::new(self.bone.clone(), ERigElementType::Bone);
        let Some(idx) = context.hierarchy.index_of(&key) else {
            return;
        };
        let current = context
            .hierarchy
            .get_transform(idx, ERigTransformType::CurrentGlobal);
        let next = if self.post_multiply {
            FRigVMFunctionMathTransformOps::mul(&current, &self.transform)
        } else {
            FRigVMFunctionMathTransformOps::mul(&self.transform, &current)
        };
        context.hierarchy.set_transform(
            idx,
            next,
            ERigTransformType::CurrentGlobal,
            self.propagate_to_children,
        );
    }
}
