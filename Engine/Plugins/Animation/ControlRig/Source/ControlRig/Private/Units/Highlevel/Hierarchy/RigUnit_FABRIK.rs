use crate::rig_hierarchy_cache::FCachedRigElement;
use crate::rig_hierarchy_defines::FRigElementKey;
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use rig_vm::rig_vm_math_library::{self as math_lib, FRigVMMathLibrary};
use ue_core::transform::FTransform;

/// N-bone Forward And Backward Reaching IK solver matching UE 6 FRigUnit_FABRIKItemArray.
#[derive(Debug, Clone)]
pub struct FRigUnitFABRIKItemArray {
    pub items: Vec<FRigElementKey>,
    pub effector_transform: FTransform,
    pub precision: f32,
    pub weight: f32,
    pub propagate_to_children: bool,
    pub max_iterations: i32,
    pub set_effector_transform: bool,
    pub cached_items: Vec<FCachedRigElement>,
}

impl Default for FRigUnitFABRIKItemArray {
    /// Initialize with precision `1.0`, `10` max iterations, and effector rotation application enabled.
    fn default() -> Self {
        Self {
            items: Vec::new(),
            effector_transform: FTransform::identity(),
            precision: 1.0,
            weight: 1.0,
            propagate_to_children: true,
            max_iterations: 10,
            set_effector_transform: true,
            cached_items: Vec::new(),
        }
    }
}

impl FRigUnit for FRigUnitFABRIKItemArray {
    /// Solve FABRIK forward/backward passes and orient each bone segment toward its solved child.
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
        let n = transforms.len();
        let orig_pos: Vec<[f64; 3]> = transforms.iter().map(|t| t.translation).collect();
        let mut pos = orig_pos.clone();
        let mut lengths = Vec::with_capacity(n - 1);
        let mut total_len = 0.0f64;
        for i in 0..(n - 1) {
            let l = math_lib::vec3_len(math_lib::vec3_sub(pos[i + 1], pos[i]));
            lengths.push(l);
            total_len += l;
        }
        let root_pos = pos[0];
        let target = self.effector_transform.translation;
        let dist_root_target = math_lib::vec3_len(math_lib::vec3_sub(target, root_pos));
        if dist_root_target >= total_len && dist_root_target > 1.0e-6 {
            let dir = math_lib::vec3_safe_normal(math_lib::vec3_sub(target, root_pos));
            for i in 0..(n - 1) {
                pos[i + 1] = math_lib::vec3_add(pos[i], math_lib::vec3_scale(dir, lengths[i]));
            }
        } else {
            let tol = f64::from(self.precision.max(1.0e-4));
            let iters = self.max_iterations.clamp(1, 64) as usize;
            for _ in 0..iters {
                if math_lib::vec3_len(math_lib::vec3_sub(pos[n - 1], target)) <= tol {
                    break;
                }
                pos[n - 1] = target;
                for i in (0..(n - 1)).rev() {
                    let dir = math_lib::vec3_safe_normal(math_lib::vec3_sub(pos[i], pos[i + 1]));
                    pos[i] = math_lib::vec3_add(pos[i + 1], math_lib::vec3_scale(dir, lengths[i]));
                }
                pos[0] = root_pos;
                for i in 0..(n - 1) {
                    let dir = math_lib::vec3_safe_normal(math_lib::vec3_sub(pos[i + 1], pos[i]));
                    pos[i + 1] = math_lib::vec3_add(pos[i], math_lib::vec3_scale(dir, lengths[i]));
                }
            }
        }
        for i in 0..(n - 1) {
            let old_dir =
                math_lib::vec3_safe_normal(math_lib::vec3_sub(orig_pos[i + 1], orig_pos[i]));
            let new_dir = math_lib::vec3_safe_normal(math_lib::vec3_sub(pos[i + 1], pos[i]));
            let delta_q = FRigVMMathLibrary::find_quat_between_normals(old_dir, new_dir);
            transforms[i].translation = pos[i];
            transforms[i].rotation =
                math_lib::quat_normalize(math_lib::quat_mul(delta_q, transforms[i].rotation));
        }
        transforms[n - 1].translation = pos[n - 1];
        if self.set_effector_transform {
            transforms[n - 1].rotation = self.effector_transform.rotation;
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
