use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;

/// Construction/setup event entry matching UE 6 FRigUnit_PrepareForExecution.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigUnitPrepareForExecution;

impl FRigUnitPrepareForExecution {
    pub const EVENT_NAME: &'static str = "PrepareForExecution";

    /// Return the static UE 6 construction event name.
    pub fn event_name() -> &'static str {
        Self::EVENT_NAME
    }
}

impl FRigUnit for FRigUnitPrepareForExecution {
    /// Set the active execution event name to `"PrepareForExecution"`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        context.event_name = Self::EVENT_NAME.to_string();
    }
}

/// Post-construction event entry matching UE 6 FRigUnit_PostPrepareForExecution.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigUnitPostPrepareForExecution;

impl FRigUnitPostPrepareForExecution {
    pub const EVENT_NAME: &'static str = "PostPrepareForExecution";

    /// Return the static UE 6 post-construction event name.
    pub fn event_name() -> &'static str {
        Self::EVENT_NAME
    }
}

impl FRigUnit for FRigUnitPostPrepareForExecution {
    /// Set the active execution event name to `"PostPrepareForExecution"`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        context.event_name = Self::EVENT_NAME.to_string();
    }
}
