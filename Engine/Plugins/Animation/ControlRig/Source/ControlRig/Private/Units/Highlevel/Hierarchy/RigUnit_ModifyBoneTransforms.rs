use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use rig_vm::rig_vm_function_math_transform::FRigVMFunctionMathTransformOps;
use ue_core::transform::FTransform;

/// Transform modification mode matching UE 6 EControlRigModifyBoneMode.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EControlRigModifyBoneMode {
    #[default]
    OverrideLocal = 0,
    OverrideGlobal = 1,
    AdditiveLocal = 2,
    AdditiveGlobal = 3,
    Max = 4,
}

/// Single bone transform edit entry matching UE 6 FRigUnit_ModifyBoneTransforms_PerBone.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigUnitModifyBoneTransformsPerBone {
    pub bone: String,
    pub transform: FTransform,
}

impl Default for FRigUnitModifyBoneTransformsPerBone {
    /// Initialize with identity transform.
    fn default() -> Self {
        Self {
            bone: String::new(),
            transform: FTransform::identity(),
        }
    }
}

/// Batch bone transform modifier matching UE 6 FRigUnit_ModifyBoneTransforms.
#[derive(Debug, Clone)]
pub struct FRigUnitModifyBoneTransforms {
    pub bone_to_modify: Vec<FRigUnitModifyBoneTransformsPerBone>,
    pub weight: f32,
    pub weight_minimum: f32,
    pub weight_maximum: f32,
    pub mode: EControlRigModifyBoneMode,
}

impl Default for FRigUnitModifyBoneTransforms {
    /// Initialize with unit weight and AdditiveLocal mode.
    fn default() -> Self {
        Self {
            bone_to_modify: Vec::new(),
            weight: 1.0,
            weight_minimum: 0.0,
            weight_maximum: 1.0,
            mode: EControlRigModifyBoneMode::AdditiveLocal,
        }
    }
}

impl FRigUnit for FRigUnitModifyBoneTransforms {
    /// Apply each bone edit entry according to `mode` when effective weight is positive.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let w = self.weight.clamp(self.weight_minimum, self.weight_maximum);
        if w <= 1.0e-6 {
            return;
        }
        for entry in &self.bone_to_modify {
            let key = FRigElementKey::new(entry.bone.clone(), ERigElementType::Bone);
            let Some(idx) = context.hierarchy.index_of(&key) else {
                continue;
            };
            match self.mode {
                EControlRigModifyBoneMode::OverrideLocal => {
                    context.hierarchy.set_transform(
                        idx,
                        entry.transform,
                        ERigTransformType::CurrentLocal,
                        true,
                    );
                }
                EControlRigModifyBoneMode::OverrideGlobal => {
                    context.hierarchy.set_transform(
                        idx,
                        entry.transform,
                        ERigTransformType::CurrentGlobal,
                        true,
                    );
                }
                EControlRigModifyBoneMode::AdditiveLocal | EControlRigModifyBoneMode::Max => {
                    let cur = context
                        .hierarchy
                        .get_transform(idx, ERigTransformType::CurrentLocal);
                    let next = FRigVMFunctionMathTransformOps::mul(&entry.transform, &cur);
                    context.hierarchy.set_transform(
                        idx,
                        next,
                        ERigTransformType::CurrentLocal,
                        true,
                    );
                }
                EControlRigModifyBoneMode::AdditiveGlobal => {
                    let cur = context
                        .hierarchy
                        .get_transform(idx, ERigTransformType::CurrentGlobal);
                    let next = FRigVMFunctionMathTransformOps::mul(&entry.transform, &cur);
                    context.hierarchy.set_transform(
                        idx,
                        next,
                        ERigTransformType::CurrentGlobal,
                        true,
                    );
                }
            }
        }
    }
}
