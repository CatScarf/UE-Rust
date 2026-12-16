use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use rig_vm::rig_vm_math_library::{self as math_lib, FRigVMMathLibrary};
use ue_core::transform::FTransform;

/// Target mode for deprecated FRigUnit_AimConstraint matching UE 6 EAimMode.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EAimMode {
    #[default]
    AimAtTarget = 0,
    OrientToTarget = 1,
    Max = 2,
}

/// Weighted aim target entry matching UE 6 FAimTarget.
#[derive(Debug, Clone, PartialEq)]
pub struct FAimTarget {
    pub weight: f32,
    pub transform: FTransform,
    pub align_vector: [f64; 3],
}

impl Default for FAimTarget {
    /// Initialize with weight `1.0`, identity transform, and `+X` align vector.
    fn default() -> Self {
        Self {
            weight: 1.0,
            transform: FTransform::identity(),
            align_vector: [1.0, 0.0, 0.0],
        }
    }
}

/// Legacy weighted aim constraint unit matching UE 6 FRigUnit_AimConstraint.
#[derive(Debug, Clone)]
pub struct FRigUnitAimConstraint {
    pub joint: String,
    pub aim_mode: EAimMode,
    pub up_mode: EAimMode,
    pub aim_vector: [f64; 3],
    pub up_vector: [f64; 3],
    pub aim_targets: Vec<FAimTarget>,
    pub up_targets: Vec<FAimTarget>,
}

impl Default for FRigUnitAimConstraint {
    /// Initialize with `+X` aim vector and `+Z` up vector.
    fn default() -> Self {
        Self {
            joint: String::new(),
            aim_mode: EAimMode::AimAtTarget,
            up_mode: EAimMode::AimAtTarget,
            aim_vector: [1.0, 0.0, 0.0],
            up_vector: [0.0, 0.0, 1.0],
            aim_targets: Vec::new(),
            up_targets: Vec::new(),
        }
    }
}

impl FRigUnit for FRigUnitAimConstraint {
    /// Compute weighted aim rotation and apply to `joint` in `context.hierarchy`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let key = FRigElementKey::new(self.joint.clone(), ERigElementType::Bone);
        let Some(idx) = context.hierarchy.index_of(&key) else {
            return;
        };
        let mut xf = context
            .hierarchy
            .get_transform(idx, ERigTransformType::CurrentGlobal);
        let mut total_w = 0.0f64;
        let mut blended_target = [0.0f64; 3];
        for t in &self.aim_targets {
            let w = f64::from(t.weight.max(0.0));
            total_w += w;
            for c in 0..3 {
                blended_target[c] += t.transform.translation[c] * w;
            }
        }
        if total_w <= 1.0e-6 {
            return;
        }
        for c in &mut blended_target {
            *c /= total_w;
        }
        let aim_dir =
            math_lib::vec3_safe_normal(math_lib::vec3_sub(blended_target, xf.translation));
        let cur_axis =
            math_lib::vec3_safe_normal(math_lib::quat_rotate_vector(xf.rotation, self.aim_vector));
        let delta = FRigVMMathLibrary::find_quat_between_normals(cur_axis, aim_dir);
        xf.rotation = math_lib::quat_normalize(math_lib::quat_mul(delta, xf.rotation));
        context
            .hierarchy
            .set_transform(idx, xf, ERigTransformType::CurrentGlobal, true);
    }
}
