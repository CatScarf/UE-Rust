use crate::rig_hierarchy_controller::URigHierarchyController;
use crate::rig_hierarchy_defines::{
    ERigBoneType, ERigControlType, FRigControlValue, FRigElementKey,
};
use crate::rig_hierarchy_elements::FRigControlSettings;
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use ue_core::transform::FTransform;

/// Reparents `child` beneath `parent` during construction matching UE 6 FRigUnit_SetDefaultParent.
#[derive(Debug, Default, Clone)]
pub struct FRigUnitSetDefaultParent {
    pub child: FRigElementKey,
    pub parent: FRigElementKey,
}

impl FRigUnit for FRigUnitSetDefaultParent {
    /// Invoke URigHierarchyController::set_parent on `context.hierarchy`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let controller = URigHierarchyController::default();
        let parent = self.parent.is_valid().then_some(&self.parent);
        controller.set_parent(&mut context.hierarchy, &self.child, parent, true);
    }
}

/// Spawns a bone procedurally during Construction matching UE 6 FRigUnit_HierarchyAddBone.
#[derive(Debug, Clone)]
pub struct FRigUnitHierarchyAddBone {
    pub name: String,
    pub parent: FRigElementKey,
    pub transform: FTransform,
    pub global_space: bool,
    pub item: FRigElementKey,
}

impl Default for FRigUnitHierarchyAddBone {
    /// Initialize with identity transform in global space.
    fn default() -> Self {
        Self {
            name: "Bone".to_string(),
            parent: FRigElementKey::default(),
            transform: FTransform::identity(),
            global_space: true,
            item: FRigElementKey::default(),
        }
    }
}

impl FRigUnit for FRigUnitHierarchyAddBone {
    /// Add a user bone through URigHierarchyController and store its created key in `item`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let controller = URigHierarchyController::default();
        let parent = self.parent.is_valid().then_some(&self.parent);
        self.item = controller.add_bone(
            &mut context.hierarchy,
            &self.name,
            parent,
            self.transform,
            self.global_space,
            ERigBoneType::User,
        );
    }
}

/// Spawns a null transform element during Construction matching UE 6 FRigUnit_HierarchyAddNull.
#[derive(Debug, Clone)]
pub struct FRigUnitHierarchyAddNull {
    pub name: String,
    pub parent: FRigElementKey,
    pub transform: FTransform,
    pub global_space: bool,
    pub item: FRigElementKey,
}

impl Default for FRigUnitHierarchyAddNull {
    /// Initialize with identity transform in global space.
    fn default() -> Self {
        Self {
            name: "Null".to_string(),
            parent: FRigElementKey::default(),
            transform: FTransform::identity(),
            global_space: true,
            item: FRigElementKey::default(),
        }
    }
}

impl FRigUnit for FRigUnitHierarchyAddNull {
    /// Add a null element through URigHierarchyController and store its key in `item`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let controller = URigHierarchyController::default();
        let parent = self.parent.is_valid().then_some(&self.parent);
        self.item = controller.add_null(
            &mut context.hierarchy,
            &self.name,
            parent,
            self.transform,
            self.global_space,
        );
    }
}

/// Spawns a control element during Construction matching UE 6 FRigUnit_HierarchyAddControlTransform.
#[derive(Debug, Clone)]
pub struct FRigUnitHierarchyAddControlTransform {
    pub name: String,
    pub parent: FRigElementKey,
    pub offset_transform: FTransform,
    pub initial_value: FTransform,
    pub settings: FRigControlSettings,
    pub item: FRigElementKey,
}

impl Default for FRigUnitHierarchyAddControlTransform {
    /// Initialize with EulerTransform control settings and identity offset/value.
    fn default() -> Self {
        let settings = FRigControlSettings {
            control_type: ERigControlType::EulerTransform,
            ..FRigControlSettings::default()
        };
        Self {
            name: "Control".to_string(),
            parent: FRigElementKey::default(),
            offset_transform: FTransform::identity(),
            initial_value: FTransform::identity(),
            settings,
            item: FRigElementKey::default(),
        }
    }
}

impl FRigUnit for FRigUnitHierarchyAddControlTransform {
    /// Add a control element through URigHierarchyController and store its key in `item`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let controller = URigHierarchyController::default();
        let parent = self.parent.is_valid().then_some(&self.parent);
        self.item = controller.add_control(
            &mut context.hierarchy,
            &self.name,
            parent,
            self.settings.clone(),
            FRigControlValue::default(),
            self.offset_transform,
            self.initial_value,
        );
    }
}

/// Removes an element and its subtree during Construction matching UE 6 FRigUnit_HierarchyRemoveElement.
#[derive(Debug, Default, Clone)]
pub struct FRigUnitHierarchyRemoveElement {
    pub item: FRigElementKey,
    pub success: bool,
}

impl FRigUnit for FRigUnitHierarchyRemoveElement {
    /// Remove `item` from `context.hierarchy`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        if let Some(idx) = context.hierarchy.index_of(&self.item) {
            context.hierarchy.topology.elements.remove(idx);
            self.success = true;
        } else {
            self.success = false;
        }
    }
}
