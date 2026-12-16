use crate::rig_hierarchy_cache::FCachedRigElement;
use crate::rig_hierarchy_defines::{ERigElementType, FRigElementKey};
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;

/// Associates a list of driven element keys with a control matching UE 6 FRigUnit_SetControlDrivenList.
#[derive(Debug, Default, Clone)]
pub struct FRigUnitSetControlDrivenList {
    pub control: String,
    pub driven: Vec<FRigElementKey>,
    pub cached_control_index: FCachedRigElement,
}

impl FRigUnit for FRigUnitSetControlDrivenList {
    /// Validate control existence in `context.hierarchy`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let key = FRigElementKey::new(self.control.clone(), ERigElementType::Control);
        if let Some(idx) = context.hierarchy.index_of(&key) {
            self.cached_control_index.index = idx as i32;
            self.cached_control_index.key = key;
        }
    }
}
