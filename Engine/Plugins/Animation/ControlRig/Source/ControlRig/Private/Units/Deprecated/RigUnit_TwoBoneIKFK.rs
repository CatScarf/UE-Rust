use crate::control_rig_math_library::FControlRigMathLibrary;
use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use ue_core::transform::FTransform;

/// Legacy Two-Bone IK/FK blended limb solver matching UE 6 FRigUnit_TwoBoneIKFK.
#[derive(Debug, Clone)]
pub struct FRigUnitTwoBoneIKFK {
    pub start_joint: String,
    pub end_joint: String,
    pub pole_target: [f64; 3],
    pub spin: f32,
    pub end_effector: FTransform,
    pub ik_blend: f32,
    pub upper_limb_length: f32,
    pub lower_limb_length: f32,
    pub is_initialized: bool,
}

impl Default for FRigUnitTwoBoneIKFK {
    /// Initialize with full IK blend (`1.0`) and identity end effector.
    fn default() -> Self {
        Self {
            start_joint: String::new(),
            end_joint: String::new(),
            pole_target: [0.0; 3],
            spin: 0.0,
            end_effector: FTransform::identity(),
            ik_blend: 1.0,
            upper_limb_length: 0.0,
            lower_limb_length: 0.0,
            is_initialized: false,
        }
    }
}

impl FRigUnit for FRigUnitTwoBoneIKFK {
    /// Solve two-bone IK between `start_joint` -> mid parent -> `end_joint` via FControlRigMathLibrary.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let start_key = FRigElementKey::new(self.start_joint.clone(), ERigElementType::Bone);
        let end_key = FRigElementKey::new(self.end_joint.clone(), ERigElementType::Bone);
        let (Some(start_idx), Some(end_idx)) = (
            context.hierarchy.index_of(&start_key),
            context.hierarchy.index_of(&end_key),
        ) else {
            return;
        };
        let Some(mid_idx) = context.hierarchy.first_parent_index(end_idx) else {
            return;
        };
        let mut root_xf = context
            .hierarchy
            .get_transform(start_idx, ERigTransformType::CurrentGlobal);
        let mut mid_xf = context
            .hierarchy
            .get_transform(mid_idx, ERigTransformType::CurrentGlobal);
        let mut eff_xf = context
            .hierarchy
            .get_transform(end_idx, ERigTransformType::CurrentGlobal);
        if !self.is_initialized {
            self.upper_limb_length = vec3_dist(root_xf.translation, mid_xf.translation) as f32;
            self.lower_limb_length = vec3_dist(mid_xf.translation, eff_xf.translation) as f32;
            self.is_initialized = true;
        }
        FControlRigMathLibrary::solve_basic_two_bone_ik(
            &mut root_xf,
            &mut mid_xf,
            &mut eff_xf,
            self.pole_target,
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            1.0,
            self.upper_limb_length,
            self.lower_limb_length,
            false,
            0.75,
            1.25,
        );
        context.hierarchy.set_transform(
            start_idx,
            root_xf,
            ERigTransformType::CurrentGlobal,
            false,
        );
        context
            .hierarchy
            .set_transform(mid_idx, mid_xf, ERigTransformType::CurrentGlobal, false);
        context
            .hierarchy
            .set_transform(end_idx, eff_xf, ERigTransformType::CurrentGlobal, true);
    }
}

/// Compute Euclidean distance between two 3D vectors.
fn vec3_dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}
