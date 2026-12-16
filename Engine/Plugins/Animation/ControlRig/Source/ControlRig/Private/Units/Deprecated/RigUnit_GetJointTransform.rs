use crate::control_rig_defines::{ETransformGetterType, ETransformSpaceMode};
use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use rig_vm::rig_vm_function_math_transform::FRigVMFunctionMathTransformOps;
use ue_core::transform::FTransform;

/// Legacy bone transform getter matching UE 6 FRigUnit_GetJointTransform.
#[derive(Debug, Clone)]
pub struct FRigUnitGetJointTransform {
    pub joint: String,
    pub getter_type: ETransformGetterType,
    pub transform_space: ETransformSpaceMode,
    pub base_transform: FTransform,
    pub base_joint: String,
    pub output: FTransform,
}

impl Default for FRigUnitGetJointTransform {
    /// Initialize querying Current GlobalSpace transform.
    fn default() -> Self {
        Self {
            joint: String::new(),
            getter_type: ETransformGetterType::Current,
            transform_space: ETransformSpaceMode::GlobalSpace,
            base_transform: FTransform::identity(),
            base_joint: String::new(),
            output: FTransform::identity(),
        }
    }
}

impl FRigUnit for FRigUnitGetJointTransform {
    /// Read `joint` transform in the requested initial/current layer and reference space.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let key = FRigElementKey::new(self.joint.clone(), ERigElementType::Bone);
        let Some(idx) = context.hierarchy.index_of(&key) else {
            self.output = FTransform::identity();
            return;
        };
        let xf_type = match (self.getter_type, self.transform_space) {
            (ETransformGetterType::Initial, ETransformSpaceMode::LocalSpace) => {
                ERigTransformType::InitialLocal
            }
            (ETransformGetterType::Initial, _) => ERigTransformType::InitialGlobal,
            (_, ETransformSpaceMode::LocalSpace) => ERigTransformType::CurrentLocal,
            _ => ERigTransformType::CurrentGlobal,
        };
        let raw = context.hierarchy.get_transform(idx, xf_type);
        self.output = match self.transform_space {
            ETransformSpaceMode::BaseSpace => {
                FRigVMFunctionMathTransformOps::make_relative(&raw, &self.base_transform)
            }
            ETransformSpaceMode::BaseJoint => {
                let b_key = FRigElementKey::new(self.base_joint.clone(), ERigElementType::Bone);
                if let Some(b_idx) = context.hierarchy.index_of(&b_key) {
                    let b_xf = context.hierarchy.get_transform(b_idx, xf_type);
                    FRigVMFunctionMathTransformOps::make_relative(&raw, &b_xf)
                } else {
                    raw
                }
            }
            _ => raw,
        };
    }
}
