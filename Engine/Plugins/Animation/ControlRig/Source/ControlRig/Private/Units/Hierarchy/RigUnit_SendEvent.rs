use crate::rig_hierarchy_defines::{ERigEvent, FRigElementKey};
use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;

/// Emits a rig event notification matching UE 6 FRigUnit_SendEvent.
#[derive(Debug, Default, Clone)]
pub struct FRigUnitSendEvent {
    pub event: ERigEvent,
    pub item: FRigElementKey,
    pub offset_in_seconds: f32,
    pub enable: bool,
    pub only_during_interaction: bool,
    pub sent_count: u32,
}

impl FRigUnit for FRigUnitSendEvent {
    /// Record the event emission when enabled and interaction gating passes.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        if !self.enable {
            return;
        }
        if self.only_during_interaction && !context.unit_context.is_interacting() {
            return;
        }
        self.sent_count = self.sent_count.wrapping_add(1);
    }
}
