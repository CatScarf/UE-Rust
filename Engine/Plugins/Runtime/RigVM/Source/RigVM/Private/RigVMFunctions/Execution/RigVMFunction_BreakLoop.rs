use crate::rig_vm_struct::FRigVMStructMeta;

/// Loop exit node matching UE 6 FRigVMFunction_BreakFromLoop.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigVMFunctionBreakFromLoop {
    pub block_to_run: String,
}

impl FRigVMFunctionBreakFromLoop {
    /// Route the shared BlockToRun register to Completed to terminate the enclosing loop.
    pub fn execute(&mut self) {
        self.block_to_run = FRigVMStructMeta::CONTROL_FLOW_COMPLETED.to_string();
    }
}
