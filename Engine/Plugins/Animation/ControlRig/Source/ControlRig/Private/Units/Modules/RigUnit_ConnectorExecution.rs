use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;

/// Event entry unit invoked during modular rig connector candidate filtering matching UE 6 FRigUnit_ConnectorExecution.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigUnitConnectorExecution;

impl FRigUnitConnectorExecution {
    pub const EVENT_NAME: &'static str = "Connector";

    /// Return the static UE 6 event name `"Connector"`.
    pub fn event_name() -> &'static str {
        Self::EVENT_NAME
    }
}

impl FRigUnit for FRigUnitConnectorExecution {
    /// Record `"Connector"` as the active event name in `context`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        context.event_name = Self::EVENT_NAME.to_string();
    }
}
