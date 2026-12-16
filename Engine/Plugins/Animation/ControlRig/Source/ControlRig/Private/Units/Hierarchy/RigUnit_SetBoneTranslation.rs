use crate::rig_hierarchy_cache::FCachedRigElement;
use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use crate::control_rig_defines::ETransformSpaceMode;

/// Sets only the translation component of a bone matching UE 6 FRigUnit_SetBoneTranslation.
#[derive(Debug, Clone)]
pub struct FRigUnitSetBoneTranslation {
    pub bone: String,
    pub translation: [f64; 3],
    pub space: ETransformSpaceMode,
    pub weight: f32,
    pub propagate_to_children: bool,
    pub cached_bone: FCachedRigElement,
}

impl Default for FRigUnitSetBoneTranslation {
    /// Initialize with zero translation, GlobalSpace, and unit weight.
    fn default() -> Self {
        Self {
            bone: String::new(),
            translation: [0.0; 3],
            space: ETransformSpaceMode::GlobalSpace,
            weight: 1.0,
            propagate_to_children: false,
            cached_bone: FCachedRigElement::default(),
        }
    }
}

impl FRigUnit for FRigUnitSetBoneTranslation {
    /// Update `bone`'s translation in `context.hierarchy`.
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
        let mut xf = context.hierarchy.get_transform(idx, xf_type);
        xf.translation = self.translation;
        context
            .hierarchy
            .set_transform(idx, xf, xf_type, self.propagate_to_children);
    }
}
