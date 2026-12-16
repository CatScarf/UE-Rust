/// Sequential execution fan-out node matching UE 6 FRigVMFunction_Sequence.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMFunctionSequence;

impl FRigVMFunctionSequence {
    /// Execute sequence node (no-op; pins share the same execute context memory).
    pub fn execute(&mut self) {}
}
