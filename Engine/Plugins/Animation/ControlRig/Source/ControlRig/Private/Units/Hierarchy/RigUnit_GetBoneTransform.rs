use crate::control_rig_defines::ETransformSpaceMode;
use crate::rig_hierarchy_cache::FCachedRigElement;
use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use ue_core::transform::FTransform;

/// Reads the current local or global transform of a bone matching UE 6 FRigUnit_GetBoneTransform.
#[derive(Debug, Clone)]
pub struct FRigUnitGetBoneTransform {
    pub bone: String,
    pub space: ETransformSpaceMode,
    pub transform: FTransform,
    pub cached_bone: FCachedRigElement,
}

impl Default for FRigUnitGetBoneTransform {
    /// Initialize reading in GlobalSpace with identity output.
    fn default() -> Self {
        Self {
            bone: String::new(),
            space: ETransformSpaceMode::GlobalSpace,
            transform: FTransform::identity(),
            cached_bone: FCachedRigElement::default(),
        }
    }
}

impl FRigUnit for FRigUnitGetBoneTransform {
    /// Fetch `bone`'s current transform from `context.hierarchy`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let key = FRigElementKey::new(self.bone.clone(), ERigElementType::Bone);
        let Some(idx) = context.hierarchy.index_of(&key) else {
            self.transform = FTransform::identity();
            return;
        };
        let xf_type = match self.space {
            ETransformSpaceMode::LocalSpace => ERigTransformType::CurrentLocal,
            _ => ERigTransformType::CurrentGlobal,
        };
        self.transform = context.hierarchy.get_transform(idx, xf_type);
    }
}
