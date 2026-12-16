use crate::rig_hierarchy_cache::FCachedRigElement;
use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use rig_vm::rig_vm_function_math_transform::FRigVMFunctionMathTransformOps;
use ue_core::transform::FTransform;

/// Computes `bone` transform relative to `space` bone matching UE 6 FRigUnit_GetRelativeBoneTransform.
#[derive(Debug, Clone)]
pub struct FRigUnitGetRelativeBoneTransform {
    pub bone: String,
    pub space: String,
    pub transform: FTransform,
    pub cached_bone: FCachedRigElement,
    pub cached_space: FCachedRigElement,
}

impl Default for FRigUnitGetRelativeBoneTransform {
    /// Initialize with identity relative transform output.
    fn default() -> Self {
        Self {
            bone: String::new(),
            space: String::new(),
            transform: FTransform::identity(),
            cached_bone: FCachedRigElement::default(),
            cached_space: FCachedRigElement::default(),
        }
    }
}

impl FRigUnit for FRigUnitGetRelativeBoneTransform {
    /// Compute `GetGlobal(bone).GetRelativeTransform(GetGlobal(space))`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let bone_key = FRigElementKey::new(self.bone.clone(), ERigElementType::Bone);
        let space_key = FRigElementKey::new(self.space.clone(), ERigElementType::Bone);
        let Some(b_idx) = context.hierarchy.index_of(&bone_key) else {
            self.transform = FTransform::identity();
            return;
        };
        let b_xf = context
            .hierarchy
            .get_transform(b_idx, ERigTransformType::CurrentGlobal);
        if let Some(s_idx) = context.hierarchy.index_of(&space_key) {
            let s_xf = context
                .hierarchy
                .get_transform(s_idx, ERigTransformType::CurrentGlobal);
            self.transform = FRigVMFunctionMathTransformOps::make_relative(&b_xf, &s_xf);
        } else {
            self.transform = b_xf;
        }
    }
}
