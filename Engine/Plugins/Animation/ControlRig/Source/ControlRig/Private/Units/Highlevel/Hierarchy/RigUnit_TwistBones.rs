use crate::rig_hierarchy_defines::FRigElementKey;
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use rig_vm::rig_vm_function_math_quaternion::FRigVMFunctionMathQuaternionOps;
use rig_vm::rig_vm_math_library as math_lib;

/// Distributes axial twist smoothly across a bone chain matching UE 6 FRigUnit_TwistBonesPerItem.
#[derive(Debug, Clone)]
pub struct FRigUnitTwistBonesPerItem {
    pub items: Vec<FRigElementKey>,
    pub twist_axis: [f64; 3],
    pub pole_axis: [f64; 3],
    pub weight: f32,
    pub propagate_to_children: bool,
}

impl Default for FRigUnitTwistBonesPerItem {
    /// Initialize with `+X` twist axis, `+Y` pole axis, and unit weight.
    fn default() -> Self {
        Self {
            items: Vec::new(),
            twist_axis: [1.0, 0.0, 0.0],
            pole_axis: [0.0, 1.0, 0.0],
            weight: 1.0,
            propagate_to_children: false,
        }
    }
}

impl FRigUnit for FRigUnitTwistBonesPerItem {
    /// Compute total twist between start and end items and interpolate incrementally along intermediate bones.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        if self.weight <= 1.0e-6 || self.items.len() < 3 {
            return;
        }
        let (Some(first_idx), Some(last_idx)) = (
            context.hierarchy.index_of(&self.items[0]),
            context
                .hierarchy
                .index_of(&self.items[self.items.len() - 1]),
        ) else {
            return;
        };
        let start_q = context
            .hierarchy
            .get_transform(first_idx, ERigTransformType::CurrentGlobal)
            .rotation;
        let end_q = context
            .hierarchy
            .get_transform(last_idx, ERigTransformType::CurrentGlobal)
            .rotation;
        let start_pole = math_lib::quat_rotate_vector(start_q, self.pole_axis);
        let end_pole = math_lib::quat_rotate_vector(end_q, self.pole_axis);
        let twist_dir =
            math_lib::vec3_safe_normal(math_lib::quat_rotate_vector(start_q, self.twist_axis));
        let dot = math_lib::vec3_dot(
            math_lib::vec3_safe_normal(start_pole),
            math_lib::vec3_safe_normal(end_pole),
        )
        .clamp(-1.0, 1.0);
        let cross = math_lib::vec3_cross(start_pole, end_pole);
        let sign = if math_lib::vec3_dot(cross, twist_dir) < 0.0 {
            -1.0
        } else {
            1.0
        };
        let total_twist = dot.acos() * sign * f64::from(self.weight.clamp(0.0, 1.0));
        let n = self.items.len();
        let denom = (n - 1) as f64;
        for (i, key) in self.items.iter().enumerate().take(n - 1).skip(1) {
            let Some(idx) = context.hierarchy.index_of(key) else {
                continue;
            };
            let angle = (total_twist * (i as f64 / denom)) as f32;
            let twist_q =
                FRigVMFunctionMathQuaternionOps::from_axis_and_angle(twist_dir, angle, None);
            let mut xf = context
                .hierarchy
                .get_transform(idx, ERigTransformType::CurrentGlobal);
            xf.rotation = math_lib::quat_normalize(math_lib::quat_mul(twist_q, xf.rotation));
            context.hierarchy.set_transform(
                idx,
                xf,
                ERigTransformType::CurrentGlobal,
                self.propagate_to_children,
            );
        }
    }
}
