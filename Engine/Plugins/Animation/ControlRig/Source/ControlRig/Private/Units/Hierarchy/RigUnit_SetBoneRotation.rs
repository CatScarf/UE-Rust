use crate::rig_hierarchy_cache::FCachedRigElement;
use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use crate::control_rig_defines::ETransformSpaceMode;
use ue_core::transform::FQuat;

/// Sets only the rotation component of a bone matching UE 6 FRigUnit_SetBoneRotation.
#[derive(Debug, Clone)]
pub struct FRigUnitSetBoneRotation {
    pub bone: String,
    pub rotation: FQuat,
    pub space: ETransformSpaceMode,
    pub weight: f32,
    pub propagate_to_children: bool,
    pub cached_bone: FCachedRigElement,
}

impl Default for FRigUnitSetBoneRotation {
    /// Initialize with identity rotation, GlobalSpace, and unit weight.
    fn default() -> Self {
        Self {
            bone: String::new(),
            rotation: FQuat([0.0, 0.0, 0.0, 1.0]),
            space: ETransformSpaceMode::GlobalSpace,
            weight: 1.0,
            propagate_to_children: false,
            cached_bone: FCachedRigElement::default(),
        }
    }
}

impl FRigUnit for FRigUnitSetBoneRotation {
    /// Update `bone`'s rotation in `context.hierarchy`.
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
        xf.rotation = self.rotation;
        context
            .hierarchy
            .set_transform(idx, xf, xf_type, self.propagate_to_children);
    }
}
