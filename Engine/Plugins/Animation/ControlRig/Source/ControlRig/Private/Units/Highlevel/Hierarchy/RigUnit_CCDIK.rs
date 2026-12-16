use crate::rig_hierarchy_cache::FCachedRigElement;
use crate::rig_hierarchy_defines::FRigElementKey;
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use rig_vm::rig_vm_function_math_quaternion::FRigVMFunctionMathQuaternionOps;
use rig_vm::rig_vm_math_library as math_lib;
use ue_core::transform::{FQuat, FTransform};

/// Per-item angular rotation limit in degrees matching UE 6 FRigUnit_CCDIK_RotationLimitPerItem.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigUnitCCDIKRotationLimitPerItem {
    pub item: FRigElementKey,
    pub limit_degrees: f32,
}

impl Default for FRigUnitCCDIKRotationLimitPerItem {
    /// Initialize with UE 6 default 30-degree limit.
    fn default() -> Self {
        Self {
            item: FRigElementKey::default(),
            limit_degrees: 30.0,
        }
    }
}

/// N-bone Cyclic Coordinate Descent IK solver matching UE 6 FRigUnit_CCDIKItemArray.
#[derive(Debug, Clone)]
pub struct FRigUnitCCDIKItemArray {
    pub items: Vec<FRigElementKey>,
    pub effector_transform: FTransform,
    pub precision: f32,
    pub weight: f32,
    pub max_iterations: i32,
    pub start_from_tail: bool,
    pub base_rotation_limit: f32,
    pub rotation_limits: Vec<FRigUnitCCDIKRotationLimitPerItem>,
    pub propagate_to_children: bool,
    pub cached_items: Vec<FCachedRigElement>,
}

impl Default for FRigUnitCCDIKItemArray {
    /// Initialize with precision `1.0`, `10` max iterations, tail-first order, and `30 deg` limit.
    fn default() -> Self {
        Self {
            items: Vec::new(),
            effector_transform: FTransform::identity(),
            precision: 1.0,
            weight: 1.0,
            max_iterations: 10,
            start_from_tail: true,
            base_rotation_limit: 30.0,
            rotation_limits: Vec::new(),
            propagate_to_children: true,
            cached_items: Vec::new(),
        }
    }
}

impl FRigUnit for FRigUnitCCDIKItemArray {
    /// Iteratively rotate each chain joint toward `effector_transform.translation` within angular limits.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        if self.weight <= 1.0e-6 || self.items.len() < 2 {
            return;
        }
        let mut indices = Vec::with_capacity(self.items.len());
        let mut transforms = Vec::with_capacity(self.items.len());
        for key in &self.items {
            let Some(idx) = context.hierarchy.index_of(key) else {
                return;
            };
            indices.push(idx);
            transforms.push(
                context
                    .hierarchy
                    .get_transform(idx, ERigTransformType::CurrentGlobal),
            );
        }
        let target = self.effector_transform.translation;
        let tol_sq = f64::from(self.precision.max(1.0e-4)).powi(2);
        let n = transforms.len();
        let iters = self.max_iterations.clamp(1, 64) as usize;
        for _ in 0..iters {
            let eff_pos = transforms[n - 1].translation;
            let err = math_lib::vec3_sub(target, eff_pos);
            if math_lib::vec3_dot(err, err) <= tol_sq {
                break;
            }
            let order: Vec<usize> = if self.start_from_tail {
                (0..(n - 1)).rev().collect()
            } else {
                (0..(n - 1)).collect()
            };
            for j in order {
                let joint_pos = transforms[j].translation;
                let to_eff = math_lib::vec3_safe_normal(math_lib::vec3_sub(
                    transforms[n - 1].translation,
                    joint_pos,
                ));
                let to_target = math_lib::vec3_safe_normal(math_lib::vec3_sub(target, joint_pos));
                let dot = math_lib::vec3_dot(to_eff, to_target).clamp(-1.0, 1.0);
                let mut angle = dot.acos();
                if angle <= 1.0e-6 {
                    continue;
                }
                let limit_deg = self
                    .rotation_limits
                    .iter()
                    .find(|l| l.item == self.items[j])
                    .map_or(self.base_rotation_limit, |l| l.limit_degrees);
                let max_rad = f64::from(limit_deg.max(0.0)).to_radians();
                if max_rad > 0.0 {
                    angle = angle.min(max_rad);
                }
                let axis = math_lib::vec3_safe_normal(math_lib::vec3_cross(to_eff, to_target));
                if math_lib::vec3_len(axis) <= 1.0e-6 {
                    continue;
                }
                let delta_q =
                    FRigVMFunctionMathQuaternionOps::from_axis_and_angle(axis, angle as f32, None);
                rotate_subtree(&mut transforms, j, joint_pos, &delta_q);
            }
        }
        for (i, &idx) in indices.iter().enumerate() {
            let prop = self.propagate_to_children && i == n - 1;
            context.hierarchy.set_transform(
                idx,
                transforms[i],
                ERigTransformType::CurrentGlobal,
                prop,
            );
        }
    }
}

/// Rotate joint `pivot_idx` and all downstream joints in `transforms` around `pivot_pos` by `delta_q`.
fn rotate_subtree(
    transforms: &mut [FTransform],
    pivot_idx: usize,
    pivot_pos: [f64; 3],
    delta_q: &FQuat,
) {
    for xf in transforms.iter_mut().skip(pivot_idx) {
        let rel = math_lib::vec3_sub(xf.translation, pivot_pos);
        let rot_rel = FRigVMFunctionMathQuaternionOps::rotate_vector(*delta_q, rel);
        xf.translation = math_lib::vec3_add(pivot_pos, rot_rel);
        xf.rotation = FRigVMFunctionMathQuaternionOps::mul(*delta_q, xf.rotation);
    }
}
