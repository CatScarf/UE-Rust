/// Loop iteration-skip node matching UE 6 FRigVMFunction_ContinueLoop.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMFunctionContinueLoop;

impl FRigVMFunctionContinueLoop {
    /// Intentionally empty; skip routing is handled by compiler-emitted JumpForward.
    pub fn execute(&mut self) {}
}
