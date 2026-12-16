use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;

/// Event entry starting the backwards/inverse solve graph matching UE 6 FRigUnit_InverseExecution.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigUnitInverseExecution;

impl FRigUnitInverseExecution {
    pub const EVENT_NAME: &'static str = "BackwardsSolve";

    /// Return the static UE 6 backwards-solve event name.
    pub fn event_name() -> &'static str {
        Self::EVENT_NAME
    }
}

impl FRigUnit for FRigUnitInverseExecution {
    /// Set the active execution context event name to `"BackwardsSolve"`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        context.event_name = Self::EVENT_NAME.to_string();
    }
}
