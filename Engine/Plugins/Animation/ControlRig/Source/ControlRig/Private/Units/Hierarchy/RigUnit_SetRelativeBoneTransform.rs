use crate::rig_hierarchy_cache::FCachedRigElement;
use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use rig_vm::rig_vm_function_math_transform::FRigVMFunctionMathTransformOps;
use ue_core::transform::FTransform;

/// Sets `bone` transform relative to `space` bone matching UE 6 FRigUnit_SetRelativeBoneTransform.
#[derive(Debug, Clone)]
pub struct FRigUnitSetRelativeBoneTransform {
    pub bone: String,
    pub space: String,
    pub transform: FTransform,
    pub weight: f32,
    pub propagate_to_children: bool,
    pub cached_bone: FCachedRigElement,
    pub cached_space_index: FCachedRigElement,
}

impl Default for FRigUnitSetRelativeBoneTransform {
    /// Initialize with identity transform and unit weight.
    fn default() -> Self {
        Self {
            bone: String::new(),
            space: String::new(),
            transform: FTransform::identity(),
            weight: 1.0,
            propagate_to_children: false,
            cached_bone: FCachedRigElement::default(),
            cached_space_index: FCachedRigElement::default(),
        }
    }
}

impl FRigUnit for FRigUnitSetRelativeBoneTransform {
    /// Compute `transform * GetGlobal(space)` and apply to `bone`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        if self.weight <= 1.0e-6 {
            return;
        }
        let b_key = FRigElementKey::new(self.bone.clone(), ERigElementType::Bone);
        let s_key = FRigElementKey::new(self.space.clone(), ERigElementType::Bone);
        let Some(b_idx) = context.hierarchy.index_of(&b_key) else {
            return;
        };
        let target = if let Some(s_idx) = context.hierarchy.index_of(&s_key) {
            let s_xf = context
                .hierarchy
                .get_transform(s_idx, ERigTransformType::CurrentGlobal);
            FRigVMFunctionMathTransformOps::mul(&self.transform, &s_xf)
        } else {
            self.transform
        };
        context.hierarchy.set_transform(
            b_idx,
            target,
            ERigTransformType::CurrentGlobal,
            self.propagate_to_children,
        );
    }
}
