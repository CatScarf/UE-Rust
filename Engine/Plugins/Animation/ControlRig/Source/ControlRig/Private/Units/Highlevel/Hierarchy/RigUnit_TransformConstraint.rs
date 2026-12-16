use crate::rig_hierarchy_defines::FRigElementKey;
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use rig_vm::rig_vm_function_math_transform::FRigVMFunctionMathTransformOps;
use ue_core::transform::FTransform;

/// Weighted transform constraint target matching UE 6 FConstraintTarget.
#[derive(Debug, Clone, PartialEq)]
pub struct FConstraintTarget {
    pub transform: FTransform,
    pub weight: f32,
    pub maintain_offset: bool,
}

impl Default for FConstraintTarget {
    /// Initialize with identity transform, unit weight, and maintain-offset enabled.
    fn default() -> Self {
        Self {
            transform: FTransform::identity(),
            weight: 1.0,
            maintain_offset: true,
        }
    }
}

/// Multi-target transform constraint unit matching UE 6 FRigUnit_TransformConstraintPerItem.
#[derive(Debug, Clone)]
pub struct FRigUnitTransformConstraintPerItem {
    pub item: FRigElementKey,
    pub base_transform: FTransform,
    pub targets: Vec<FConstraintTarget>,
    pub use_initial_transforms: bool,
    pub offsets: Vec<FTransform>,
}

impl Default for FRigUnitTransformConstraintPerItem {
    /// Initialize with identity base transform and current transform evaluation.
    fn default() -> Self {
        Self {
            item: FRigElementKey::default(),
            base_transform: FTransform::identity(),
            targets: Vec::new(),
            use_initial_transforms: false,
            offsets: Vec::new(),
        }
    }
}

impl FRigUnit for FRigUnitTransformConstraintPerItem {
    /// Blend weighted target transforms (with optional initial offsets) onto `item`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let Some(idx) = context.hierarchy.index_of(&self.item) else {
            return;
        };
        if self.offsets.len() != self.targets.len() {
            let item_xf = context.hierarchy.get_transform(
                idx,
                if self.use_initial_transforms {
                    ERigTransformType::InitialGlobal
                } else {
                    ERigTransformType::CurrentGlobal
                },
            );
            self.offsets = self
                .targets
                .iter()
                .map(|t| {
                    if t.maintain_offset {
                        FRigVMFunctionMathTransformOps::make_relative(&item_xf, &t.transform)
                    } else {
                        FTransform::identity()
                    }
                })
                .collect();
        }
        let mut total_w = 0.0f64;
        let mut acc_t = [0.0f64; 3];
        for (target, offset) in self.targets.iter().zip(self.offsets.iter()) {
            let w = f64::from(target.weight.max(0.0));
            if w <= 0.0 {
                continue;
            }
            let xf = FRigVMFunctionMathTransformOps::mul(offset, &target.transform);
            for c in 0..3 {
                acc_t[c] += xf.translation[c] * w;
            }
            total_w += w;
        }
        if total_w > 1.0e-6 {
            let mut out = context
                .hierarchy
                .get_transform(idx, ERigTransformType::CurrentGlobal);
            for c in 0..3 {
                out.translation[c] = acc_t[c] / total_w;
            }
            context
                .hierarchy
                .set_transform(idx, out, ERigTransformType::CurrentGlobal, true);
        }
    }
}
