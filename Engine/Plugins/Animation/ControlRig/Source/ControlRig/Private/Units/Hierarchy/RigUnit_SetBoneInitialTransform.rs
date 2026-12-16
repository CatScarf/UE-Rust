use crate::rig_hierarchy_cache::FCachedRigElement;
use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use crate::control_rig_defines::ETransformSpaceMode;
use ue_core::transform::FTransform;

/// Sets a bone's initial local or global transform matching UE 6 FRigUnit_SetBoneInitialTransform.
#[derive(Debug, Clone)]
pub struct FRigUnitSetBoneInitialTransform {
    pub bone: String,
    pub transform: FTransform,
    pub result: FTransform,
    pub space: ETransformSpaceMode,
    pub propagate_to_children: bool,
    pub cached_bone: FCachedRigElement,
}

impl Default for FRigUnitSetBoneInitialTransform {
    /// Initialize setting initial transform in GlobalSpace.
    fn default() -> Self {
        Self {
            bone: String::new(),
            transform: FTransform::identity(),
            result: FTransform::identity(),
            space: ETransformSpaceMode::GlobalSpace,
            propagate_to_children: false,
            cached_bone: FCachedRigElement::default(),
        }
    }
}

impl FRigUnit for FRigUnitSetBoneInitialTransform {
    /// Write `transform` into `bone`'s initial transform slot.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let key = FRigElementKey::new(self.bone.clone(), ERigElementType::Bone);
        let Some(idx) = context.hierarchy.index_of(&key) else {
            return;
        };
        let xf_type = match self.space {
            ETransformSpaceMode::LocalSpace => ERigTransformType::InitialLocal,
            _ => ERigTransformType::InitialGlobal,
        };
        context
            .hierarchy
            .set_transform(idx, self.transform, xf_type, self.propagate_to_children);
        self.result = self.transform;
    }
}
