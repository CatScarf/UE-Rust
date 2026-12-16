use crate::control_rig_defines::ETransformSpaceMode;
use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use crate::rig_unit_control::FTransformFilter;
use rig_vm::rig_vm_function_math_transform::FRigVMFunctionMathTransformOps;
use ue_core::transform::FTransform;

/// Legacy FK transform application mode matching UE 6 EApplyTransformMode.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EApplyTransformMode {
    #[default]
    Override = 0,
    Additive = 1,
    Max = 2,
}

/// Legacy FK bone setter unit matching UE 6 FRigUnit_ApplyFK.
#[derive(Debug, Clone)]
pub struct FRigUnitApplyFK {
    pub joint: String,
    pub transform: FTransform,
    pub filter: FTransformFilter,
    pub apply_transform_mode: EApplyTransformMode,
    pub apply_transform_space: ETransformSpaceMode,
    pub base_transform: FTransform,
    pub base_joint: String,
}

impl Default for FRigUnitApplyFK {
    /// Initialize with Override mode in GlobalSpace and identity transforms.
    fn default() -> Self {
        Self {
            joint: String::new(),
            transform: FTransform::identity(),
            filter: FTransformFilter::default(),
            apply_transform_mode: EApplyTransformMode::Override,
            apply_transform_space: ETransformSpaceMode::GlobalSpace,
            base_transform: FTransform::identity(),
            base_joint: String::new(),
        }
    }
}

impl FRigUnit for FRigUnitApplyFK {
    /// Apply `transform` onto `joint` in the requested space and override/additive mode.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let key = FRigElementKey::new(self.joint.clone(), ERigElementType::Bone);
        let Some(idx) = context.hierarchy.index_of(&key) else {
            return;
        };
        let xf_type = match self.apply_transform_space {
            ETransformSpaceMode::LocalSpace => ERigTransformType::CurrentLocal,
            _ => ERigTransformType::CurrentGlobal,
        };
        let target = match self.apply_transform_mode {
            EApplyTransformMode::Override | EApplyTransformMode::Max => self.transform,
            EApplyTransformMode::Additive => {
                let current = context.hierarchy.get_transform(idx, xf_type);
                FRigVMFunctionMathTransformOps::mul(&self.transform, &current)
            }
        };
        context.hierarchy.set_transform(idx, target, xf_type, true);
    }
}
