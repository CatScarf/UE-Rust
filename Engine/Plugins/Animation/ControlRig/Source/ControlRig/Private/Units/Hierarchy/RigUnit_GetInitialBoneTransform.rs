use crate::control_rig_defines::ETransformSpaceMode;
use crate::rig_hierarchy_cache::FCachedRigElement;
use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use ue_core::transform::FTransform;

/// Reads a bone's initial local or global transform matching UE 6 FRigUnit_GetInitialBoneTransform.
#[derive(Debug, Clone)]
pub struct FRigUnitGetInitialBoneTransform {
    pub bone: String,
    pub space: ETransformSpaceMode,
    pub transform: FTransform,
    pub cached_bone: FCachedRigElement,
}

impl Default for FRigUnitGetInitialBoneTransform {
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

impl FRigUnit for FRigUnitGetInitialBoneTransform {
    /// Fetch `bone`'s initial transform from `context.hierarchy`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let key = FRigElementKey::new(self.bone.clone(), ERigElementType::Bone);
        let Some(idx) = context.hierarchy.index_of(&key) else {
            self.transform = FTransform::identity();
            return;
        };
        let xf_type = match self.space {
            ETransformSpaceMode::LocalSpace => ERigTransformType::InitialLocal,
            _ => ERigTransformType::InitialGlobal,
        };
        self.transform = context.hierarchy.get_transform(idx, xf_type);
    }
}
