use super::Result;
use super::{EUnary, FRigVMHost, FRigVMMemory, FRigVMOperand as Arg, FRigVMValue as Value};

/// Supply plugin-specific units without coupling the VM to a world or skeleton.
pub trait FRigVMUnitRegistry {
    /// Resolve a native unit and update its output handles.
    fn dispatch(
        &mut self,
        name: &str,
        arguments: &[Arg],
        memory: &mut FRigVMMemory<'_>,
    ) -> Result<()>;
}

pub struct FRigVMDispatch<'a, 'vm, T> {
    pub memory: &'a mut FRigVMMemory<'vm>,
    pub units: &'a mut T,
}

impl Value {
    /// Read an exact native float input.
    pub fn float(&self) -> Result<f32> {
        match self {
            Self::Float(v) => Ok(*v),
            _ => Err("Expected float".into()),
        }
    }

    /// Read an exact native name or enum label.
    pub fn name(&self) -> Result<&str> {
        match self {
            Self::Name(v) => Ok(v),
            _ => Err("Expected name".into()),
        }
    }

    /// Extract the three double coordinates of a native vector.
    pub fn vector(&self) -> Result<[f64; 3]> {
        let mut v = [0.; 3];
        for (x, k) in v.iter_mut().zip(["X", "Y", "Z"]) {
            let Self::Double(value) = self.member(k).map_err(|e| format!("Vector {k}: {e}"))?
            else {
                return Err(format!("Expected double {k}"));
            };
            *x = *value;
        }
        Ok(v)
    }
}

impl<T: FRigVMUnitRegistry> FRigVMHost for FRigVMDispatch<'_, '_, T> {
    /// Update a scalar or clear a block name without changing the reflected property type.
    fn unary(&mut self, operation: EUnary, address: Arg) -> Result<()> {
        let current = self
            .memory
            .get(address)
            .map_err(|e| format!("Unary read: {e}"))?;
        let value = match (operation, current) {
            (EUnary::Zero, Value::Name(_)) => Value::Name("None".into()),
            (EUnary::Zero, Value::Int(_)) => Value::Int(0),
            (EUnary::Bool(b), Value::Bool(_)) => Value::Bool(b),
            (EUnary::Increment, Value::Int(x)) => Value::Int(x.wrapping_add(1)),
            (EUnary::Decrement, Value::Int(x)) => Value::Int(x.wrapping_sub(1)),
            _ => return Err(format!("Invalid unary operand {address:?}")),
        };
        self.memory
            .set(address, value)
            .map_err(|e| format!("Unary store: {e}"))
    }

    /// Snapshot the source before mutating a potentially overlapping property.
    fn copy(&mut self, source: Arg, target: Arg) -> Result<()> {
        let value = self
            .memory
            .get(source)
            .map_err(|e| format!("Copy input: {e}"))?
            .clone();
        self.memory
            .set(target, value)
            .map_err(|e| format!("Copy output: {e}"))
    }

    /// Compare reflected scalar and aggregate register values.
    fn equal(&self, left: Arg, right: Arg) -> Result<bool> {
        let a = self
            .memory
            .get(left)
            .map_err(|e| format!("Left input: {e}"))?;
        let b = self
            .memory
            .get(right)
            .map_err(|e| format!("Right input: {e}"))?;
        Ok(a == b)
    }

    /// Require a boolean predicate instead of coercing a numeric register.
    fn condition(&self, address: Arg) -> Result<bool> {
        match self
            .memory
            .get(address)
            .map_err(|e| format!("Predicate: {e}"))?
        {
            Value::Bool(b) => Ok(*b),
            _ => Err("Non-boolean condition".into()),
        }
    }

    /// Read the current reflected block selector.
    fn label(&self, address: Arg) -> Result<&str> {
        self.memory
            .get(address)
            .and_then(Value::name)
            .map_err(|e| format!("Block selector: {e}"))
    }

    /// Dispatch built-in control flow and vector operations before consulting the owning plugin.
    fn execute(&mut self, function: usize, args: &[Arg]) -> Result<()> {
        let name = self
            .memory
            .vm
            .functions
            .get(function)
            .ok_or_else(|| format!("Missing callable {function}"))?
            .as_str();
        let value = |arg| {
            self.memory
                .get(arg)
                .map_err(|e| format!("{name} input: {e}"))
        };
        let (out, result) = match (name, args) {
            ("FRigVMFunction_ControlFlowBranch::Execute", [condition, block]) => {
                let next = if self.label(*block)? != "None" {
                    "Completed"
                } else if self.condition(*condition)? {
                    "True"
                } else {
                    "False"
                };
                (*block, Value::Name(next.into()))
            }
            (select, [condition, a, b, target])
                if select.starts_with("DISPATCH_RigVMDispatch_If::") =>
            {
                let chosen = if self.condition(*condition)? { *a } else { *b };
                return self
                    .copy(chosen, *target)
                    .map_err(|e| format!("Select: {e}"));
            }
            ("FRigVMFunction_MathFloatAdd::Execute", [a, b, target]) => (
                *target,
                Value::Float(value(*a)?.float()? + value(*b)?.float()?),
            ),
            ("FRigVMFunction_MathFloatLess::Execute", [a, b, target]) => (
                *target,
                Value::Bool(value(*a)?.float()? < value(*b)?.float()?),
            ),
            (
                "FRigVMFunction_MathVectorAdd::Execute" | "FRigVMFunction_MathVectorSub::Execute",
                [a, b, target],
            ) => {
                let a = value(*a)?.vector()?;
                let b = value(*b)?.vector()?;
                let add = name == "FRigVMFunction_MathVectorAdd::Execute";
                let v: [f64; 3] =
                    std::array::from_fn(|i| if add { a[i] + b[i] } else { a[i] - b[i] });
                (*target, Value::coordinates(v))
            }
            _ => {
                return self
                    .units
                    .dispatch(name, args, self.memory)
                    .map_err(|e| format!("{name}: {e}"));
            }
        };
        self.memory
            .set(out, result)
            .map_err(|e| format!("{name} result: {e}"))
    }
}
