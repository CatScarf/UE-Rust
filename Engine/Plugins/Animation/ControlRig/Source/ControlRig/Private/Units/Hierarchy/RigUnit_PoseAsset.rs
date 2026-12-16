use crate::control_rig_pose::FControlRigControlPose;
use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;

/// Applies a stored ControlRig pose asset onto the hierarchy matching UE 6 FRigUnit_PoseAsset.
#[derive(Debug, Default, Clone)]
pub struct FRigUnitApplyPoseAsset {
    pub pose: FControlRigControlPose,
    pub apply_local: bool,
    pub weight: f32,
}

impl FRigUnit for FRigUnitApplyPoseAsset {
    /// Write stored pose element transforms into `context.hierarchy` when `weight > 0`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        if self.weight <= 1.0e-6 {
            return;
        }
        let xf_type = if self.apply_local {
            ERigTransformType::CurrentLocal
        } else {
            ERigTransformType::CurrentGlobal
        };
        for copy in &self.pose.copy_of_controls {
            let key = FRigElementKey::new(copy.name.clone(), ERigElementType::Control);
            if let Some(idx) = context.hierarchy.index_of(&key) {
                let xf = if self.apply_local {
                    copy.local_transform
                } else {
                    copy.global_transform
                };
                context.hierarchy.set_transform(idx, xf, xf_type, false);
            }
        }
    }
}
