use super::{EUnary, FRigVMByteCode, FRigVMInstruction as Op, FRigVMOperand as Arg, Result};

/// Resolve reflected registers and native units in the owning animation or rig instance.
pub trait FRigVMHost {
    /// Perform an in-place primitive operation using the register's reflected type.
    fn unary(&mut self, operation: EUnary, address: Arg) -> Result<()>;
    /// Copy compatible values through resolved property paths.
    fn copy(&mut self, source: Arg, target: Arg) -> Result<()>;
    /// Compare reflected values for the equality instructions.
    fn equal(&self, left: Arg, right: Arg) -> Result<bool>;
    /// Fetch a boolean for a conditional jump.
    fn condition(&self, address: Arg) -> Result<bool>;
    /// Resolve the current control flow block's FName.
    fn label(&self, address: Arg) -> Result<&str>;
    /// Invoke a native unit with ordered arguments including output registers.
    fn execute(&mut self, function: usize, args: &[Arg]) -> Result<()>;
}

pub struct FRigVMExecuteContext<'a, H> {
    code: &'a FRigVMByteCode,
    host: &'a mut H,
}

impl<'a, H: FRigVMHost> FRigVMExecuteContext<'a, H> {
    /// Bind one VM instance without sharing mutable execution state with other poses.
    pub fn new(code: &'a FRigVMByteCode, host: &'a mut H) -> Self {
        Self { code, host }
    }

    /// Find a contiguous block label or its Completed continuation.
    fn branch(&self, pc: usize, first: usize, label: &str) -> Result<usize> {
        let branches = self
            .code
            .branches
            .get(first..)
            .ok_or("Missing branch table")?;
        let mut completed = None;
        for branch in branches.iter().take_while(|b| b.owner == pc) {
            if branch.label.eq_ignore_ascii_case(label) {
                return Ok(branch.first);
            }
            if branch.label.eq_ignore_ascii_case("Completed") {
                completed = Some(branch.first)
            }
        }
        completed.ok_or_else(|| format!("No branch for {label}"))
    }

    /// Advance the PC after a successful native call or select an explicit continuation.
    fn step(&mut self, pc: usize) -> Result<Option<usize>> {
        let instruction = self
            .code
            .instructions
            .get(pc)
            .ok_or("Program counter outside instruction table")?;
        match instruction {
            Op::Exit => return Ok(None),
            Op::Unary(op, arg) => self
                .host
                .unary(*op, *arg)
                .map_err(|e| format!("Unary {op:?}: {e}"))?,
            Op::Copy { source, target, .. } => self
                .host
                .copy(*source, *target)
                .map_err(|e| format!("Copy {source:?} to {target:?}: {e}"))?,
            Op::Compare {
                left,
                right,
                result,
                equal,
            } => {
                let value = self
                    .host
                    .equal(*left, *right)
                    .map_err(|e| format!("Compare: {e}"))?;
                self.host
                    .unary(EUnary::Bool(value == *equal), *result)
                    .map_err(|e| format!("Comparison output: {e}"))?
            }
            Op::Execute { function, args } => self
                .host
                .execute(*function, args)
                .map_err(|e| format!("Dispatch {function}: {e}"))?,
            Op::Jump { target, condition } => {
                if let Some((arg, expected)) = condition
                    && self
                        .host
                        .condition(*arg)
                        .map_err(|e| format!("Condition: {e}"))?
                        != *expected
                {
                    return Ok(Some(pc + 1));
                }
                return Ok(Some(*target));
            }
            Op::Branch { label, first } => {
                let name = self
                    .host
                    .label(*label)
                    .map_err(|e| format!("Read block label: {e}"))?;
                return self
                    .branch(pc, *first, name)
                    .map(Some)
                    .map_err(|e| format!("Select block: {e}"));
            }
        }
        Ok(Some(pc + 1))
    }

    /// Bound backward jumps while permitting repeated unit dispatches in control flow loops.
    pub fn run(&mut self, event: &str, budget: usize) -> Result<usize> {
        let mut pc = *self
            .code
            .entries
            .get(event)
            .ok_or_else(|| format!("Unknown RigVM entry {event}"))?;
        for visited in 1..=budget {
            match self
                .step(pc)
                .map_err(|e| format!("{event} instruction {pc}: {e}"))?
            {
                Some(next) => pc = next,
                None => return Ok(visited),
            }
        }
        Err(format!("{event} exhausted {budget} instructions at {pc}"))
    }
}
