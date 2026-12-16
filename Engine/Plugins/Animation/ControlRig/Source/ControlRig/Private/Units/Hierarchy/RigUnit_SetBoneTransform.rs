use crate::rig_hierarchy_cache::FCachedRigElement;
use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use crate::control_rig_defines::ETransformSpaceMode;
use ue_core::transform::FTransform;

/// Sets a bone's current local or global transform matching UE 6 FRigUnit_SetBoneTransform.
#[derive(Debug, Clone)]
pub struct FRigUnitSetBoneTransform {
    pub bone: String,
    pub transform: FTransform,
    pub result: FTransform,
    pub space: ETransformSpaceMode,
    pub weight: f32,
    pub propagate_to_children: bool,
    pub cached_bone: FCachedRigElement,
}

impl Default for FRigUnitSetBoneTransform {
    /// Initialize with GlobalSpace, unit weight, and identity transforms.
    fn default() -> Self {
        Self {
            bone: String::new(),
            transform: FTransform::identity(),
            result: FTransform::identity(),
            space: ETransformSpaceMode::GlobalSpace,
            weight: 1.0,
            propagate_to_children: false,
            cached_bone: FCachedRigElement::default(),
        }
    }
}

impl FRigUnit for FRigUnitSetBoneTransform {
    /// Write `transform` onto `bone` in `context.hierarchy`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        if self.weight <= 1.0e-6 {
            return;
        }
        let key = FRigElementKey::new(self.bone.clone(), ERigElementType::Bone);
        let Some(idx) = context.hierarchy.index_of(&key) else {
            return;
        };
        let xf_type = match self.space {
            ETransformSpaceMode::LocalSpace => ERigTransformType::CurrentLocal,
            _ => ERigTransformType::CurrentGlobal,
        };
        context
            .hierarchy
            .set_transform(idx, self.transform, xf_type, self.propagate_to_children);
        self.result = self.transform;
    }
}
