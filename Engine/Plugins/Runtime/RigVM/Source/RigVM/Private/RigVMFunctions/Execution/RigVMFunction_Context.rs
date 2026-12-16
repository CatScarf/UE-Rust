/// Context inspection node matching UE 6 FRigVMFunction_IsHostBeingDebugged.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMFunctionIsHostBeingDebugged {
    pub result: bool,
}

impl FRigVMFunctionIsHostBeingDebugged {
    /// Populate Result from the current execution context's host debug flag.
    pub fn execute(&mut self, is_host_being_debugged: bool) {
        self.result = is_host_being_debugged;
    }
}
