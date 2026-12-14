use super::{Reader, Result};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ERigVMMemoryType {
    Work,
    Literal,
    External,
    Debug,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FRigVMOperand {
    pub memory: ERigVMMemoryType,
    pub index: u16,
    pub path: Option<u16>,
}

#[derive(Debug, Clone, Copy)]
pub enum EUnary {
    Zero,
    Bool(bool),
    Increment,
    Decrement,
}

#[derive(Debug)]
pub enum FRigVMInstruction {
    Unary(EUnary, FRigVMOperand),
    Copy {
        source: FRigVMOperand,
        target: FRigVMOperand,
        register_type: u8,
    },
    Compare {
        left: FRigVMOperand,
        right: FRigVMOperand,
        result: FRigVMOperand,
        equal: bool,
    },
    Jump {
        target: usize,
        condition: Option<(FRigVMOperand, bool)>,
    },
    Branch {
        label: FRigVMOperand,
        first: usize,
    },
    Execute {
        function: usize,
        args: Vec<FRigVMOperand>,
    },
    Exit,
}

#[derive(Debug)]
pub struct FRigVMBranchInfo {
    pub label: String,
    pub owner: usize,
    pub argument: i32,
    pub first: usize,
    pub end: usize,
}

#[derive(Debug, Default)]
pub struct FRigVMByteCode {
    pub instructions: Vec<FRigVMInstruction>,
    pub entries: BTreeMap<String, usize>,
    pub branches: Vec<FRigVMBranchInfo>,
}

impl Reader<'_, '_> {
    /// Decode a register and optional property path in its memory bank.
    fn operand(&mut self) -> Result<FRigVMOperand> {
        let memory = match self.byte()? {
            0 => ERigVMMemoryType::Work,
            1 => ERigVMMemoryType::Literal,
            2 => ERigVMMemoryType::External,
            3 => ERigVMMemoryType::Debug,
            k => return Err(format!("Unknown memory bank {k}")),
        };
        let index = self.word()?;
        let path = self.word()?;
        if index == u16::MAX {
            return Err("Invalid register".into());
        }
        Ok(FRigVMOperand {
            memory,
            index,
            path: (path != u16::MAX).then_some(path),
        })
    }

    /// Resolve signed instruction offsets once so the interpreter never wraps a program counter.
    fn jump(&mut self, pc: usize, op: u8) -> Result<FRigVMInstruction> {
        let test = if op >= 76 {
            Some(self.operand()?)
        } else {
            None
        };
        let offset = self
            .ar
            .count("jump offset")
            .map_err(|e| format!("Jump at {pc}: {e}"))?;
        let target = match (op - 73) % 3 {
            0 => Some(offset),
            1 => pc.checked_add(offset),
            _ => pc.checked_sub(offset),
        }
        .ok_or("Jump outside program")?;
        let condition = match test {
            Some(arg) => Some((
                arg,
                self.ar.boolean().map_err(|e| format!("Jump test: {e}"))?,
            )),
            None => None,
        };
        Ok(FRigVMInstruction::Jump { target, condition })
    }

    /// Read a native dispatch with its inline list of argument handles.
    fn execute_op(&mut self) -> Result<FRigVMInstruction> {
        let function = usize::from(self.word()?);
        let count = self.word()?;
        let first = self.word()?;
        let predicates = self.word()?;
        if predicates != 0 {
            return Err(format!("Unsupported predicate range {first}+{predicates}"));
        }
        let args = (0..count)
            .map(|i| self.operand().map_err(|e| format!("Argument {i}: {e}")))
            .collect::<Result<_>>()?;
        Ok(FRigVMInstruction::Execute { function, args })
    }

    /// Read deterministic bytecode, checking both the archive discriminator and embedded operation.
    fn instruction(&mut self, pc: usize) -> Result<FRigVMInstruction> {
        use FRigVMInstruction as Op;
        let op = self.byte()?;
        if op == 80 {
            return Ok(Op::Exit);
        }
        if self.byte()? != op {
            return Err(format!("Mismatched instruction discriminator {op}"));
        }
        Ok(match op {
            65 => Op::Unary(EUnary::Zero, self.operand()?),
            66 | 67 => Op::Unary(EUnary::Bool(op == 67), self.operand()?),
            68 => {
                let source = self.operand()?;
                let target = self.operand()?;
                if self.version < 18 {
                    self.word()?;
                }
                Op::Copy {
                    source,
                    target,
                    register_type: self.byte()?,
                }
            }
            69 | 70 => Op::Unary(
                if op == 69 {
                    EUnary::Increment
                } else {
                    EUnary::Decrement
                },
                self.operand()?,
            ),
            71 | 72 => Op::Compare {
                left: self.operand()?,
                right: self.operand()?,
                result: self.operand()?,
                equal: op == 71,
            },
            73..=78 => self.jump(pc, op).map_err(|e| format!("Jump: {e}"))?,
            100 => Op::Branch {
                label: self.operand()?,
                first: self
                    .ar
                    .count("first branch")
                    .map_err(|e| format!("Branch: {e}"))?,
            },
            101 => self.execute_op().map_err(|e| format!("Execute: {e}"))?,
            _ => return Err(format!("Unsupported RigVM opcode {op}")),
        })
    }
}

impl FRigVMByteCode {
    /// Parse a reflected entry record whose default instruction index is elided.
    fn entry(s: &str) -> Result<(String, usize)> {
        let mut name = None;
        let mut index = 0;
        let fields = s
            .strip_prefix('(')
            .and_then(|s| s.strip_suffix(')'))
            .ok_or("Malformed entry record")?;
        for field in fields.split(',') {
            let (key, value) = field
                .trim()
                .split_once('=')
                .ok_or("Malformed entry field")?;
            match key {
                "Name" => name = Some(value.trim_matches('"').to_owned()),
                "InstructionIndex" => {
                    index = value.parse().map_err(|e| format!("Entry index: {e}"))?
                }
                _ => return Err(format!("Unknown entry field {key}")),
            }
        }
        Ok((
            name.filter(|s| !s.is_empty()).ok_or("Missing event name")?,
            index,
        ))
    }

    /// Link event names and eager or lazy branch spans to instruction indices.
    pub(super) fn read(r: &mut Reader<'_, '_>) -> Result<Self> {
        let mut code = Self::default();
        for pc in 0..r.count("instructions")? {
            let offset = r.ar.position;
            code.instructions.push(
                r.instruction(pc)
                    .map_err(|e| format!("Instruction {pc} at {offset}: {e}"))?,
            );
        }
        for n in 0..r.count("entries")? {
            let text = r.ar.string().map_err(|e| format!("Event {n}: {e}"))?;
            let (key, pc) = Self::entry(&text).map_err(|e| format!("Entry {n}: {e}"))?;
            if pc >= code.instructions.len() || code.entries.insert(key, pc).is_some() {
                return Err(format!("Invalid or duplicate event {text}"));
            }
        }
        for index in 0..r.count("branches")? {
            let id =
                r.ar.count("branch id")
                    .map_err(|e| format!("Branch {index}: {e}"))?;
            let label = r.ar.string().map_err(|e| format!("Branch label: {e}"))?;
            let owner =
                r.ar.count("branch owner")
                    .map_err(|e| format!("Branch {label}: {e}"))?;
            let argument =
                r.ar.i32("branch argument")
                    .map_err(|e| format!("Branch argument: {e}"))?;
            let first = usize::from(r.word()?);
            let end = usize::from(r.word()?) + 1;
            if id != index
                || first > end
                || end > code.instructions.len()
                || owner >= code.instructions.len()
            {
                return Err(format!("Invalid branch {label} at {owner}: {first}..{end}"));
            }
            code.branches.push(FRigVMBranchInfo {
                label,
                owner,
                argument,
                first,
                end,
            })
        }
        Ok(code)
    }

    /// Visit all addressable handles, including destinations and conditional operands.
    pub fn operands(&self) -> impl Iterator<Item = &FRigVMOperand> {
        use FRigVMInstruction as Op;
        self.instructions.iter().flat_map(|op| {
            let mut items = [None; 3];
            let mut args: &[FRigVMOperand] = &[];
            match op {
                Op::Unary(_, x)
                | Op::Branch { label: x, .. }
                | Op::Jump {
                    condition: Some((x, _)),
                    ..
                } => items[0] = Some(x),
                Op::Copy { source, target, .. } => items = [Some(source), Some(target), None],
                Op::Compare {
                    left,
                    right,
                    result,
                    ..
                } => items = [Some(left), Some(right), Some(result)],
                Op::Execute { args: a, .. } => args = a,
                _ => {}
            }
            items.into_iter().flatten().chain(args)
        })
    }
}
