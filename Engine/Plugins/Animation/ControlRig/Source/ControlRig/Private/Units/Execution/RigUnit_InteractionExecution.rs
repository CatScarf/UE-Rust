use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;

/// Event entry triggered during interactive viewport manipulation matching UE 6 FRigUnit_InteractionExecution.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigUnitInteractionExecution;

impl FRigUnitInteractionExecution {
    pub const EVENT_NAME: &'static str = "Interaction";

    /// Return the static UE 6 interaction event name.
    pub fn event_name() -> &'static str {
        Self::EVENT_NAME
    }
}

impl FRigUnit for FRigUnitInteractionExecution {
    /// Record `"Interaction"` as the active execution event name.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        context.event_name = Self::EVENT_NAME.to_string();
    }
}
