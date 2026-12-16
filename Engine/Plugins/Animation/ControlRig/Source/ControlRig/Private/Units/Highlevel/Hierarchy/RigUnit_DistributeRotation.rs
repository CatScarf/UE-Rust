use crate::rig_hierarchy_defines::FRigElementKey;
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use rig_vm::rig_vm_function_math_quaternion::FRigVMFunctionMathQuaternionOps;
use ue_core::transform::FQuat;

/// Rotation keyframe along a normalized chain ratio `[0, 1]` matching UE 6 FRigUnit_DistributeRotation_Rotation.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigUnitDistributeRotationEntry {
    pub rotation: FQuat,
    pub ratio: f32,
}

impl Default for FRigUnitDistributeRotationEntry {
    /// Initialize with identity rotation at ratio `0.0`.
    fn default() -> Self {
        Self {
            rotation: FQuat([0.0, 0.0, 0.0, 1.0]),
            ratio: 0.0,
        }
    }
}

/// Distributes interpolated rotations across an item chain matching UE 6 FRigUnit_DistributeRotationForItemArray.
#[derive(Debug, Default, Clone)]
pub struct FRigUnitDistributeRotationForItemArray {
    pub items: Vec<FRigElementKey>,
    pub rotations: Vec<FRigUnitDistributeRotationEntry>,
    pub weight: f32,
    pub propagate_to_children: bool,
}

impl FRigUnit for FRigUnitDistributeRotationForItemArray {
    /// Sample piecewise-slerped rotations across `items` and apply onto each item's local transform.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        if self.weight <= 1.0e-6 || self.items.is_empty() || self.rotations.is_empty() {
            return;
        }
        let n = self.items.len();
        let denom = (n.saturating_sub(1)).max(1) as f32;
        for (i, key) in self.items.iter().enumerate() {
            let Some(idx) = context.hierarchy.index_of(key) else {
                continue;
            };
            let t = i as f32 / denom;
            let rot = sample_rotation(&self.rotations, t);
            let mut xf = context
                .hierarchy
                .get_transform(idx, ERigTransformType::CurrentLocal);
            xf.rotation = FRigVMFunctionMathQuaternionOps::mul(xf.rotation, rot);
            context.hierarchy.set_transform(
                idx,
                xf,
                ERigTransformType::CurrentLocal,
                self.propagate_to_children,
            );
        }
    }
}

/// Sample piecewise-linearly slerped rotation from sorted `entries` at `t`.
fn sample_rotation(entries: &[FRigUnitDistributeRotationEntry], t: f32) -> FQuat {
    if entries.len() == 1 || t <= entries[0].ratio {
        return entries[0].rotation;
    }
    for w in entries.windows(2) {
        if t <= w[1].ratio {
            let span = (w[1].ratio - w[0].ratio).max(1.0e-6);
            let alpha = ((t - w[0].ratio) / span).clamp(0.0, 1.0);
            return FRigVMFunctionMathQuaternionOps::slerp(w[0].rotation, w[1].rotation, alpha);
        }
    }
    entries
        .last()
        .map_or(FQuat([0.0, 0.0, 0.0, 1.0]), |e| e.rotation)
}
