use crate::rig_vm_log::{ERigVMLogSeverity, FRigVMLog, FRigVMLogSettings};

/// User-defined graph entry event node matching UE 6 FRigVMFunction_UserDefinedEvent.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigVMFunctionUserDefinedEvent {
    pub event_name: String,
}

impl FRigVMFunctionUserDefinedEvent {
    /// Return the node display label or "Invalid Event" when EventName is None.
    pub fn get_unit_label(&self) -> String {
        if self.event_name.is_empty() || self.event_name.eq_ignore_ascii_case("None") {
            return "Invalid Event".to_string();
        }
        self.event_name.clone()
    }

    /// Execute the user-defined event and invoke optional trait callbacks when traits were set up.
    pub fn execute(
        &self,
        previous_op_was_setup_traits: bool,
        mut on_event_traits: impl FnMut(&str),
        log: Option<&mut FRigVMLog>,
    ) -> bool {
        if self.event_name.is_empty() || self.event_name.eq_ignore_ascii_case("None") {
            if let Some(vm_log) = log {
                vm_log.report(
                    FRigVMLogSettings::new(ERigVMLogSeverity::Error, false),
                    "UserDefinedEvent",
                    0,
                    "Unable to run event - EventName is None.",
                );
            }
            return false;
        }
        if previous_op_was_setup_traits {
            on_event_traits(&self.event_name);
        }
        true
    }
}
