use crate::rig_hierarchy_defines::FRigElementKey;
use crate::rig_hierarchy_element_defines::ERigTransformType;

/// Base user-workflow options carrying selected rig elements matching UE 6 UControlRigWorkflowOptions.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UControlRigWorkflowOptions {
    pub selection: Vec<FRigElementKey>,
}

impl UControlRigWorkflowOptions {
    /// Return true when at least one rig element is selected.
    pub fn ensure_at_least_one_rig_element_selected(&self) -> bool {
        !self.selection.is_empty()
    }
}

/// Transform workflow options selecting which hierarchy transform layer to query matching UE 6 UControlRigTransformWorkflowOptions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UControlRigTransformWorkflowOptions {
    pub base: UControlRigWorkflowOptions,
    pub transform_type: ERigTransformType,
}

impl Default for UControlRigTransformWorkflowOptions {
    /// Default to `CurrentGlobal` transform space matching UE 6.
    fn default() -> Self {
        Self {
            base: UControlRigWorkflowOptions::default(),
            transform_type: ERigTransformType::CurrentGlobal,
        }
    }
}
