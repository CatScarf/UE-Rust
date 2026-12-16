use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;

/// Entry event unit starting the forward solve graph matching UE 6 FRigUnit_BeginExecution.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigUnitBeginExecution;

impl FRigUnitBeginExecution {
    pub const EVENT_NAME: &'static str = "ForwardsSolve";

    /// Return the static UE 6 forward-solve event name.
    pub fn event_name() -> &'static str {
        Self::EVENT_NAME
    }
}

impl FRigUnit for FRigUnitBeginExecution {
    /// Set the active execution context event name to `"ForwardsSolve"`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        context.event_name = Self::EVENT_NAME.to_string();
    }
}
