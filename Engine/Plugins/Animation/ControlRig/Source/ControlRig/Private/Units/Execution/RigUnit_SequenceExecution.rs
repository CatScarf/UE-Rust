use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;

/// Fan-out execution sequence node (A, B, C, D) matching UE 6 FRigUnit_SequenceExecution.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigUnitSequenceExecution {
    pub executed_branches: u8,
}

impl FRigUnit for FRigUnitSequenceExecution {
    /// Mark all four sequential execution branches as triggered.
    fn execute(&mut self, _context: &mut FControlRigExecuteContext) {
        self.executed_branches = 4;
    }
}
