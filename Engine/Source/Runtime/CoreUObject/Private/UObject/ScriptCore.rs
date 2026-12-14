use crate::{
    UFunction,
    package::FPackage,
    script::{FExpression, FScript, Operand},
};
use std::collections::BTreeMap;

#[path = "ScriptClass.rs"]
mod linked;
pub use linked::{FGeneratedClassData, FPersistentUberGraphFrame, FScriptClass};

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Void,
    Object(i32),
    ExternalObject(String, String),
    SelfObject,
    Subsystem(i32),
    Struct(String, Vec<Value>),
    Bit(String, bool),
    Name(String),
    Int(i32),
    Float(f32),
    Double(f64),
    Bool(bool),
    Vector([f64; 3]),
    Vector2([f64; 2]),
    InputAction([f64; 3]),
    String(String),
}

/// Resolve native calls through the current receiver's explicitly registered methods.
pub trait ScriptObject {
    const OUTPUTS: &'static [(&'static str, &'static [usize])];
    /// Identify output slots before evaluating the corresponding local references.
    fn output_slots(&self, name: &str) -> &'static [usize] {
        Self::OUTPUTS
            .iter()
            .find_map(|(key, slots)| (*key == name).then_some(*slots))
            .unwrap_or_default()
    }
    /// Read a reflected field from the current receiver.
    fn property(&self, name: &str) -> Result<Value, String> {
        Err(format!("Unknown instance property {name}"))
    }
    /// Resolve an explicit context separately from the current script object.
    fn invoke_on(
        &mut self,
        target: &Value,
        name: &str,
        args: &mut [Value],
    ) -> Result<Value, String> {
        if *target == Value::SelfObject {
            return self
                .invoke(name, args)
                .map_err(|e| format!("Self call {name}: {e}"));
        }
        Err(format!("Unsupported receiver {target:?} for {name}"))
    }
    /// Dispatch a fully evaluated parameter list.
    fn invoke(&mut self, name: &str, args: &mut [Value]) -> Result<Value, String>;
}

pub struct FFrame<'p> {
    package: &'p FPackage,
    pub locals: BTreeMap<String, Value>,
    pub flow_stack: Vec<usize>,
    pub code: usize,
    remaining: usize,
    class: Option<&'p FScriptClass<'p>>,
    depth: usize,
    persistent: FPersistentUberGraphFrame,
}

impl<'p> FFrame<'p> {
    /// Bind arguments in serialized property order, excluding return slots.
    pub fn new(
        package: &'p FPackage,
        function: &UFunction<'_>,
        args: &[Value],
    ) -> Result<Self, String> {
        let mut locals = BTreeMap::new();
        let mut inputs = args.iter();
        for p in &function.properties {
            if p.is_parameter() && p.flags & 0x400 == 0 {
                let value = inputs
                    .next()
                    .ok_or_else(|| format!("Missing parameter {}", p.name))?;
                if p.flags & 0x08000100 == 0x100 && *value == Value::Void {
                    continue;
                }
                if !matches!(
                    (p.kind.as_str(), value),
                    ("IntProperty", Value::Int(_))
                        | ("FloatProperty", Value::Float(_))
                        | ("DoubleProperty", Value::Double(_))
                        | ("BoolProperty", Value::Bool(_))
                        | (
                            "ObjectProperty",
                            Value::Object(_) | Value::ExternalObject(..) | Value::SelfObject
                        )
                        | ("StrProperty", Value::String(_))
                        | (
                            "StructProperty",
                            Value::Vector(_) | Value::Vector2(_) | Value::InputAction(_)
                        )
                ) {
                    return Err(format!("Parameter {} expects {}", p.name, p.kind));
                }
                locals.insert(p.name.clone(), value.clone());
            }
        }
        if inputs.next().is_some() {
            return Err(format!("Too many parameters for {}", function.name));
        }
        Ok(Self {
            package,
            locals,
            flow_stack: Vec::new(),
            code: 0,
            remaining: 100_000,
            class: None,
            depth: 0,
            persistent: Default::default(),
        })
    }

    /// Execute statement boundaries with a finite instruction budget and a separate flow stack.
    pub fn execute(
        &mut self,
        script: &FScript<'_>,
        object: &mut impl ScriptObject,
    ) -> Result<Value, String> {
        loop {
            let pc = self.code;
            let expr = script
                .statement(pc)
                .ok_or_else(|| format!("No statement at {pc}"))?;
            self.code = expr.end;
            self.charge()
                .map_err(|e| format!("Instruction at {pc}: {e}"))?;
            let args = expr.operands.as_slice();
            match (expr.token, args) {
                (0x04, [Operand::Expr(value)]) => {
                    return self
                        .eval(value, object)
                        .map_err(|e| format!("Return at {pc}: {e}"));
                }
                (0x06, [Operand::Target(target)]) => self.code = *target,
                (0x07, [Operand::Target(target), Operand::Expr(condition)]) => {
                    if !self
                        .condition(condition, object)
                        .map_err(|e| format!("Branch at {pc}: {e}"))?
                    {
                        self.code = *target;
                    }
                }
                (0x4c, [Operand::Target(target)]) => self.flow_stack.push(*target),
                (0x4d, []) => {
                    self.code = self
                        .flow_stack
                        .pop()
                        .ok_or_else(|| format!("Empty flow stack at {pc}"))?
                }
                (0x4e, [Operand::Expr(value)]) => {
                    let Value::Int(offset) = self
                        .eval(value, object)
                        .map_err(|e| format!("Computed jump at {pc}: {e}"))?
                    else {
                        return Err(format!("Expected integer jump at {pc}"));
                    };
                    self.code =
                        usize::try_from(offset).map_err(|e| format!("Jump to {offset}: {e}"))?;
                }
                (0x4f, [Operand::Expr(condition)]) => {
                    if !self
                        .condition(condition, object)
                        .map_err(|e| format!("Flow condition at {pc}: {e}"))?
                    {
                        self.code = self
                            .flow_stack
                            .pop()
                            .ok_or_else(|| format!("Empty conditional flow stack at {pc}"))?;
                    }
                }
                (0x53, []) => return Err("Reached script terminator without returning".into()),
                _ => {
                    self.eval(expr, object)
                        .map_err(|e| format!("Statement at {pc}: {e}"))?;
                }
            }
        }
    }

    /// Count both branch-only loops and nested expression work.
    fn charge(&mut self) -> Result<(), String> {
        self.remaining = self
            .remaining
            .checked_sub(1)
            .ok_or("Script execution limit reached")?;
        Ok(())
    }

    /// Require a boolean condition rather than implicitly converting numeric values.
    fn condition(
        &mut self,
        expr: &FExpression<'_>,
        object: &mut impl ScriptObject,
    ) -> Result<bool, String> {
        match self
            .eval(expr, object)
            .map_err(|e| format!("Evaluate condition: {e}"))?
        {
            Value::Bool(b) => Ok(b),
            v => Err(format!("Expected bool, got {v:?}")),
        }
    }

    /// Evaluate a Kismet expression recursively, preserving f32 and f64 conversions.
    fn eval(
        &mut self,
        e: &FExpression<'_>,
        object: &mut impl ScriptObject,
    ) -> Result<Value, String> {
        use Operand::{Bytes, Expr, Property};
        self.charge()
            .map_err(|err| format!("Expression at {}: {err}", e.offset))?;
        match (e.token, e.operands.as_slice()) {
            (0x0b | 0x50 | 0x5a | 0x5e, []) => Ok(Value::Void),
            (0x00 | 0x48, [Property(p)]) => {
                let name = p.path.first().ok_or("Empty local property path")?;
                self.locals
                    .get(name)
                    .cloned()
                    .ok_or_else(|| format!("Uninitialized local {name}"))
            }
            (0x0f, [Property(_), Expr(dst), Expr(src)])
            | (0x14 | 0x5f | 0x60, [Expr(dst), Expr(src)]) => {
                let (0x00 | 0x48, [Property(p)]) = (dst.token, dst.operands.as_slice()) else {
                    return Err(format!("Unsupported destination at {}", dst.offset));
                };
                let name = p.path.first().ok_or("Missing destination property")?;
                let value = self
                    .eval(src, object)
                    .map_err(|err| format!("Assign {name}: {err}"))?;
                self.locals.insert(name.clone(), value);
                Ok(Value::Void)
            }
            (0x64, [Property(p), Expr(value)]) => {
                let name = p.path.first().ok_or("Empty persistent property")?;
                let v = self
                    .eval(value, object)
                    .map_err(|e| format!("Persistent value {name}: {e}"))?;
                self.assign_graph(p.owner, name, v)
                    .map_err(|e| format!("Store graph variable: {e}"))?;
                Ok(Value::Void)
            }
            (0x01, [Property(p)]) => {
                let name = p.path.first().ok_or("Missing instance field")?;
                object
                    .property(name)
                    .map_err(|e| format!("Instance {name}: {e}"))
            }
            (0x11, [Property(p), Bytes([value])]) => Ok(Value::Bit(
                p.path.first().ok_or("Missing bit name")?.clone(),
                *value != 0,
            )),
            (0x1f, [Bytes(bytes)]) => {
                let literal = bytes.strip_suffix(&[0]).ok_or("Unterminated string")?;
                Ok(Value::String(
                    std::str::from_utf8(literal)
                        .map_err(|e| format!("String constant: {e}"))?
                        .to_owned(),
                ))
            }
            (0x34, [Bytes(bytes)]) => {
                let literal = bytes
                    .strip_suffix(&[0, 0])
                    .ok_or("Unterminated wide string")?;
                let (pairs, rest) = literal.as_chunks::<2>();
                if !rest.is_empty() {
                    return Err("Odd wide string length".into());
                }
                let units = pairs
                    .iter()
                    .copied()
                    .map(u16::from_le_bytes)
                    .collect::<Vec<_>>();
                Ok(Value::String(
                    String::from_utf16(&units).map_err(|e| format!("Wide constant: {e}"))?,
                ))
            }
            (0x21, [Operand::Name(name)]) => Ok(Value::Name(name.clone())),
            (0x2f, [Operand::Object(index), Bytes(_), values @ ..]) => {
                let kind = self
                    .package
                    .object(*index)
                    .map_err(|e| format!("Struct type {index}: {e}"))?;
                let mut fields = Vec::with_capacity(values.len());
                for operand in values {
                    let Expr(field) = operand else {
                        return Err(format!("Invalid {kind} field"));
                    };
                    fields.push(
                        self.eval(field, object)
                            .map_err(|e| format!("Struct {kind}: {e}"))?,
                    );
                }
                Ok(Value::Struct(kind.to_owned(), fields))
            }
            (0x51, [Expr(value)]) => self
                .eval(value, object)
                .map_err(|e| format!("Interface context: {e}")),
            (0x19 | 0x1a, [Expr(target), Bytes(_), Property(_), Expr(body)]) => {
                let receiver = self
                    .eval(target, object)
                    .map_err(|err| format!("Context at {}: {err}", e.offset))?;
                if receiver == Value::Object(0) {
                    return if e.token == 0x1a {
                        Ok(Value::Void)
                    } else {
                        Err(format!("Null context at {}", e.offset))
                    };
                }
                let name = body
                    .call(self.package)
                    .map_err(|e| format!("Context method: {e}"))?
                    .ok_or("Expected context call")?;
                let mut args = Vec::new();
                for arg in body.operands.iter().skip(1) {
                    let Expr(param) = arg else {
                        return Err(format!("Invalid {name} argument"));
                    };
                    args.push(
                        self.eval(param, object)
                            .map_err(|e| format!("Context argument {name}: {e}"))?,
                    );
                }
                object
                    .invoke_on(&receiver, name, &mut args)
                    .map_err(|e| format!("Receiver of {name}: {e}"))
            }
            (0x17, []) => Ok(Value::SelfObject),
            (0x1d | 0x5b, [Bytes(b)]) => Ok(Value::Int(i32::from_le_bytes(
                (*b).try_into().map_err(|e| format!("Integer: {e}"))?,
            ))),
            (0x1e, [Bytes(b)]) => Ok(Value::Float(f32::from_le_bytes(
                (*b).try_into().map_err(|e| format!("Float: {e}"))?,
            ))),
            (0x20, [Operand::Object(i)]) => Ok(Value::Object(*i)),
            (0x24 | 0x2c, [Bytes([n])]) => Ok(Value::Int((*n).into())),
            (0x25, []) => Ok(Value::Int(0)),
            (0x26, []) => Ok(Value::Int(1)),
            (0x27 | 0x28, []) => Ok(Value::Bool(e.token == 0x27)),
            (0x2a, []) => Ok(Value::Object(0)),
            (0x37, [Bytes(b)]) => Ok(Value::Double(f64::from_le_bytes(
                (*b).try_into().map_err(|e| format!("Double: {e}"))?,
            ))),
            (0x38, [Bytes([kind]), Expr(src)]) => {
                let v = self
                    .eval(src, object)
                    .map_err(|e| format!("Cast source: {e}"))?;
                match (*kind, v) {
                    (1, Value::Object(i)) => Ok(Value::Bool(i != 0)),
                    (1, Value::SelfObject | Value::ExternalObject(..)) => Ok(Value::Bool(true)),
                    (3, Value::Double(n)) => Ok(Value::Float(n as f32)),
                    (4, Value::Float(n)) => Ok(Value::Double(n.into())),
                    (k, v) => Err(format!("Unsupported cast {k} from {v:?}")),
                }
            }
            (0x1b | 0x1c | 0x45 | 0x46 | 0x68, [_, params @ ..]) => {
                let name = e
                    .call(self.package)
                    .map_err(|err| format!("Call lookup: {err}"))?
                    .ok_or("Missing target")?;
                let index = match e.operands.first() {
                    Some(Operand::Object(i)) => Some(*i),
                    _ => None,
                };
                let out = object.output_slots(name);
                let script_outputs = self.script_outputs(name, index);
                let mut destinations = Vec::new();
                let mut args = Vec::new();
                for (i, p) in params.iter().enumerate() {
                    let Expr(arg) = p else {
                        return Err(format!("Invalid argument {i} of {name}"));
                    };
                    if out.contains(&i) || script_outputs.contains(&i) {
                        let (0x00 | 0x48, [Property(p)]) = (arg.token, arg.operands.as_slice())
                        else {
                            return Err(format!("Expected local output {i} for {name}"));
                        };
                        destinations.push((i, p.path.first().ok_or("Missing output path")?));
                        args.push(Value::Void);
                        continue;
                    }
                    args.push(
                        self.eval(arg, object)
                            .map_err(|e| format!("{name} argument {i}: {e}"))?,
                    );
                }
                let result = self
                    .dispatch(object, name, index, &mut args)
                    .map_err(|err| format!("Invoke {name}: {err}"))?;
                for (i, key) in destinations {
                    self.locals.insert(key.clone(), args[i].clone());
                }
                Ok(result)
            }
            _ => Err(format!(
                "Unsupported VM expression {:#04x} at {}",
                e.token, e.offset
            )),
        }
    }
}
