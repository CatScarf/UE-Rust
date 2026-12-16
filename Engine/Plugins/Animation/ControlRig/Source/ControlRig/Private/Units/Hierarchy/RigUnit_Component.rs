use crate::rig_hierarchy_defines::{FRigComponentKey, FRigElementKey};
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;

/// Queries the component key for an element and component name matching UE 6 FRigUnit_Component.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigUnitMakeComponentKey {
    pub element_key: FRigElementKey,
    pub component_name: String,
    pub component_key: FRigComponentKey,
}

impl FRigUnit for FRigUnitMakeComponentKey {
    /// Assemble `component_key` from `element_key` and `component_name`.
    fn execute(&mut self, _context: &mut FControlRigExecuteContext) {
        self.component_key =
            FRigComponentKey::new(self.element_key.clone(), self.component_name.clone());
    }
}

/// Splits a component key into its owning element key and component name.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigUnitBreakComponentKey {
    pub component_key: FRigComponentKey,
    pub element_key: FRigElementKey,
    pub component_name: String,
}

impl FRigUnit for FRigUnitBreakComponentKey {
    /// Extract `element_key` and `component_name` from `component_key`.
    fn execute(&mut self, _context: &mut FControlRigExecuteContext) {
        self.element_key = self.component_key.element_key.clone();
        self.component_name = self.component_key.name.clone();
    }
}
