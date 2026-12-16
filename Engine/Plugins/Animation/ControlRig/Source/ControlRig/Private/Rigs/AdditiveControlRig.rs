use crate::rig_hierarchy::URigHierarchy;
use crate::rig_hierarchy_controller::URigHierarchyController;
use crate::rig_hierarchy_defines::{
    ERigBoneType, ERigControlType, ERigElementType, FRigControlValue, FRigElementKey,
};
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_hierarchy_elements::FRigControlSettings;
use rig_vm::rig_vm_function_math_transform::FRigVMFunctionMathTransformOps;
use ue_core::transform::FTransform;

/// Per-bone additive evaluation pair linking control delta onto a target bone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FAdditiveBoneUnit {
    pub bone_key: FRigElementKey,
    pub control_key: FRigElementKey,
    pub weight: u32,
}

/// Additive per-joint layer ControlRig matching UE 6 UAdditiveControlRig.
#[derive(Debug, Default, Clone)]
pub struct UAdditiveControlRig {
    pub hierarchy: URigHierarchy,
    pub controller: URigHierarchyController,
    pub add_bone_units: Vec<FAdditiveBoneUnit>,
}

impl UAdditiveControlRig {
    /// Derive UE 6's additive control name (`<BoneName>_CONTROL`).
    pub fn control_name(bone_name: &str) -> String {
        format!("{bone_name}_CONTROL")
    }

    /// Derive UE 6's additive null/space name (`<BoneName>_NULL`).
    pub fn null_name(bone_name: &str) -> String {
        format!("{bone_name}_NULL")
    }

    /// Populate bones, per-bone null parents, and additive controls from a skeleton bone list.
    pub fn create_rig_elements(&mut self, bones: &[(String, Option<String>, FTransform)]) {
        self.hierarchy.reset();
        self.add_bone_units.clear();
        for (name, parent, local_xf) in bones {
            let parent_key = parent
                .as_ref()
                .map(|p| FRigElementKey::new(p.clone(), ERigElementType::Bone));
            let bone_key = self.controller.add_bone(
                &mut self.hierarchy,
                name,
                parent_key.as_ref(),
                *local_xf,
                false,
                ERigBoneType::Imported,
            );
            let null_key = self.controller.add_null(
                &mut self.hierarchy,
                &Self::null_name(name),
                Some(&bone_key),
                FTransform::identity(),
                false,
            );
            let settings = FRigControlSettings {
                control_type: ERigControlType::Transform,
                ..FRigControlSettings::default()
            };
            let control_key = self.controller.add_control(
                &mut self.hierarchy,
                &Self::control_name(name),
                Some(&null_key),
                settings,
                FRigControlValue::Transform(FTransform::identity()),
                FTransform::identity(),
                FTransform::identity(),
            );
            self.add_bone_units.push(FAdditiveBoneUnit {
                bone_key,
                control_key,
                weight: 100,
            });
        }
    }

    /// Execute the additive forward solve, composing each control's local delta onto its bone.
    pub fn execute_forward_solve(&mut self) -> bool {
        for unit in &self.add_bone_units {
            let (Some(bone_idx), Some(ctrl_idx)) = (
                self.hierarchy.index_of(&unit.bone_key),
                self.hierarchy.index_of(&unit.control_key),
            ) else {
                continue;
            };
            let bone_local = self
                .hierarchy
                .get_transform(bone_idx, ERigTransformType::CurrentLocal);
            let ctrl_local = self
                .hierarchy
                .get_transform(ctrl_idx, ERigTransformType::CurrentLocal);
            let combined = FRigVMFunctionMathTransformOps::mul(&ctrl_local, &bone_local);
            self.hierarchy
                .set_transform(bone_idx, combined, ERigTransformType::CurrentLocal, true);
        }
        true
    }
}
