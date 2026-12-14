use crate::{
    UFunction,
    package::FPackage,
    script::{FExpression, FScript, Operand},
};
use std::collections::BTreeMap;

#[path = "PropertyStruct.rs"]
mod property_struct;

#[path = "ScriptDelegate.rs"]
mod delegates;
pub use delegates::EDelegateOperation;

#[path = "ScriptArray.rs"]
mod arrays;
pub use arrays::FScriptArray;

#[path = "ScriptClass.rs"]
mod linked;
pub use linked::{FGeneratedClassData, FPersistentUberGraphFrame, FScriptClass};

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Void,
    Array(FScriptArray),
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
    Vector3f([f32; 3]),
    Rotator([f64; 3]),
    Quat(ue_core::transform::FQuat),
    Transform(Box<ue_core::transform::FTransform>),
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
    /// Identify native arguments that carry an input value and receive edits.
    fn reference_slots(&self, _name: &str) -> &'static [usize] {
        &[]
    }

    /// Ask the live receiver whether a virtual function belongs to another class layer.
    fn redirects_virtual(&self, _name: &str) -> bool {
        false
    }

    /// Modify an instance multicast property without exposing its storage to bytecode.
    fn mutate_delegate(
        &mut self,
        _owner: &Value,
        field: &str,
        _op: EDelegateOperation,
        _callback: Option<&Value>,
    ) -> Result<(), String> {
        Err(format!("Cannot modify multicast property {field}"))
    }

    /// Broadcast a named instance delegate after evaluating the signature's arguments.
    fn broadcast(&mut self, field: &str, _args: &[Value]) -> Result<(), String> {
        Err(format!("No multicast binding for {field}"))
    }

    /// Read a reflected field from the current receiver.
    fn property(&self, name: &str) -> Result<Value, String> {
        Err(format!("Unknown instance property {name}"))
    }
    /// Assign a native instance field or a reflected path within one of its structures.
    fn set_property(&mut self, path: &[&str], _value: Value) -> Result<(), String> {
        Err(format!(
            "Instance property {} is not writable",
            path.join(".")
        ))
    }

    /// Assign a reflected member on a component or another script object.
    fn set_property_on(&mut self, target: &Value, name: &str, value: Value) -> Result<(), String> {
        if target == &Value::SelfObject {
            return self
                .set_property(&[name], value)
                .map_err(|e| format!("Self field {name}: {e}"));
        }
        Err(format!("No writable field {name} on {target:?}"))
    }

    /// Read a reflected field on an explicit object context.
    fn property_on(&self, target: &Value, name: &str) -> Result<Value, String> {
        if *target == Value::SelfObject {
            return self
                .property(name)
                .map_err(|e| format!("Self field {name}: {e}"));
        }
        Err(format!("No field {name} on {target:?}"))
    }

    /// Check a runtime object against the class requested by a Blueprint cast.
    fn is_a(&self, target: &Value, class: &str) -> Result<bool, String> {
        match target {
            Value::Object(0) => Ok(false),
            Value::ExternalObject(kind, _) => {
                Ok(kind.eq_ignore_ascii_case(class) || class == "Object")
            }
            _ => Err(format!("Missing class metadata for {target:?} as {class}")),
        }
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
    /// Preserve the owner of a final call crossing the generated class package boundary.
    fn invoke_import(
        &mut self,
        _owner: &str,
        name: &str,
        args: &mut [Value],
    ) -> Result<Value, String> {
        self.invoke(name, args)
            .map_err(|e| format!("Imported function {name}: {e}"))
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
    array_defaults: BTreeMap<String, FScriptArray>,
}

impl<'p> FFrame<'p> {
    /// Bind arguments in serialized property order, excluding return slots.
    pub fn new(
        package: &'p FPackage,
        function: &UFunction<'_>,
        args: &[Value],
    ) -> Result<Self, String> {
        let mut locals = BTreeMap::new();
        // Early component overlap signatures start at OtherActor and omit the sender.
        let legacy_overlap = package.summary.ue4 < 500
            && function.name.contains("Component")
            && function.name.contains("OverlapSignature")
            && function
                .properties
                .iter()
                .find(|p| p.is_parameter())
                .is_some_and(|p| p.name == "OtherActor")
            && args.len()
                == function
                    .properties
                    .iter()
                    .filter(|p| p.is_parameter())
                    .count()
                    + 1;
        let mut inputs = args[usize::from(legacy_overlap)..].iter();
        let mut array_defaults = BTreeMap::new();
        for p in &function.properties {
            if p.kind == "ArrayProperty" {
                let inner = p
                    .inner
                    .first()
                    .ok_or_else(|| format!("Missing inner type of {}", p.name))?;
                array_defaults.insert(p.name.clone(), FScriptArray::empty(&inner.kind));
            }
            if p.is_parameter() && p.flags & 0x400 == 0 {
                let value = inputs
                    .next()
                    .ok_or_else(|| format!("Missing parameter {}", p.name))?;
                if p.kind == "FloatProperty"
                    && package.summary.ue5 < 1004
                    && let Value::Double(n) = value
                {
                    if !(*n as f32).is_finite() {
                        return Err(format!("Float conversion out of range for {}", p.name));
                    }
                    locals.insert(p.name.clone(), Value::Float(*n as f32));
                    continue;
                }
                if p.flags & 0x08000100 == 0x100 && *value == Value::Void {
                    continue;
                }
                if !matches!(
                    (p.kind.as_str(), value),
                    (
                        "IntProperty" | "ByteProperty" | "EnumProperty",
                        Value::Int(_)
                    ) | ("ArrayProperty", Value::Array(_))
                        | ("NameProperty", Value::Name(_))
                        | ("FloatProperty", Value::Float(_))
                        | ("DoubleProperty", Value::Double(_))
                        | ("BoolProperty", Value::Bool(_))
                        | (
                            "ObjectProperty",
                            Value::Object(_) | Value::ExternalObject(..) | Value::SelfObject
                        )
                        | ("StrProperty" | "TextProperty", Value::String(_))
                        | (
                            "StructProperty",
                            Value::Vector(_)
                                | Value::Vector2(_)
                                | Value::InputAction(_)
                                | Value::Vector3f(_)
                                | Value::Rotator(_)
                                | Value::Quat(_)
                                | Value::Transform(_)
                                | Value::Struct(..)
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
            array_defaults,
        })
    }

    /// Follow the struct context chain of an instance lvalue without evaluating it twice.
    fn instance_destination<'a>(
        mut expression: &'a FExpression<'_>,
    ) -> Result<Option<Vec<&'a str>>, String> {
        let mut path = Vec::new();
        loop {
            match (expression.token, expression.operands.as_slice()) {
                (0x42, [Operand::Property(p), Operand::Expr(base)]) => {
                    path.push(p.path.first().ok_or("Empty member destination")?.as_str());
                    expression = base;
                }
                (0x01, [Operand::Property(p)]) => {
                    path.push(p.path.first().ok_or("Empty instance destination")?.as_str());
                    path.reverse();
                    return Ok(Some(path));
                }
                _ => return Ok(None),
            }
        }
    }

    /// Execute statement boundaries with a finite instruction budget and a separate flow stack.
    pub fn execute(
        &mut self,
        script: &FScript<'_>,
        object: &mut impl ScriptObject,
    ) -> Result<Value, String> {
        for (name, default) in std::mem::take(&mut self.array_defaults) {
            self.locals.entry(name).or_insert(Value::Array(default));
        }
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
            (0x31, [Expr(dest), values @ ..]) => self
                .set_array(dest, values, object)
                .map_err(|e| format!("Array assignment: {e}")),
            (0x65, [Property(_), Bytes(count), values @ ..]) => self
                .array_const(count, values, object)
                .map_err(|e| format!("Make array: {e}")),
            (0x6b, [Expr(_), Expr(_)]) => {
                let addr = self
                    .address(e, object)
                    .map_err(|err| format!("Array reference: {err}"))?;
                self.read_address(&addr)
                    .map_err(|err| format!("Read array reference: {err}"))
            }
            (0x69, [Bytes(_), Operand::Target(_), Expr(index), arms @ ..]) => {
                let key = self
                    .eval(index, object)
                    .map_err(|e| format!("Switch index: {e}"))?;
                let mut pending = arms;
                while let [Expr(case), Operand::Target(_), Expr(result), tail @ ..] = pending {
                    let value = self
                        .eval(case, object)
                        .map_err(|e| format!("Case key: {e}"))?;
                    if key.identical(&value) {
                        return self
                            .eval(result, object)
                            .map_err(|e| format!("Selected case: {e}"));
                    }
                    pending = tail;
                }
                let [Expr(default)] = pending else {
                    return Err("Missing switch default".into());
                };
                self.eval(default, object)
                    .map_err(|e| format!("Switch default: {e}"))
            }
            (0x00 | 0x48, [Property(p)]) => {
                let name = p.path.first().ok_or("Empty local property path")?;
                self.locals
                    .get(name)
                    .cloned()
                    .ok_or_else(|| format!("Uninitialized local {name}"))
            }
            (0x0f, [Property(_), Expr(dst), Expr(src)])
            | (0x0f | 0x14 | 0x5f | 0x60, [Expr(dst), Expr(src)]) => {
                if let (0x19 | 0x1a, [Expr(target), Bytes(_), Property(_), Expr(member)]) =
                    (dst.token, dst.operands.as_slice())
                    && let (0x01, [Property(field)]) = (member.token, member.operands.as_slice())
                {
                    let key = field.path.first().ok_or("Missing context field")?;
                    let receiver = self
                        .eval(target, object)
                        .map_err(|e| format!("Write receiver {key}: {e}"))?;
                    let value = self
                        .eval(src, object)
                        .map_err(|e| format!("Write source {key}: {e}"))?;
                    object
                        .set_property_on(&receiver, key, value)
                        .map_err(|e| format!("Set context field {key}: {e}"))?;
                    return Ok(Value::Void);
                }
                if let Some(path) = Self::instance_destination(dst)
                    .map_err(|e| format!("Instance assignment: {e}"))?
                {
                    let value = self
                        .eval(src, object)
                        .map_err(|e| format!("Evaluate {}: {e}", path.join(".")))?;
                    object
                        .set_property(&path, value)
                        .map_err(|e| format!("Write {}: {e}", path.join(".")))?;
                    return Ok(Value::Void);
                }
                let addr = self
                    .address(dst, object)
                    .map_err(|e| format!("Assignment destination: {e}"))?;
                let value = self
                    .eval(src, object)
                    .map_err(|err| format!("Assign {}: {err}", addr.name))?;
                self.store_at(addr, value)
                    .map_err(|e| format!("Commit assignment: {e}"))?;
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
            (0x22 | 0x23 | 0x2b | 0x41, [Bytes(bytes)]) => Value::spatial_literal(e.token, bytes)
                .map_err(|err| format!("Math literal at {}: {err}", e.offset)),
            (0x42, [Property(p), Expr(base)]) => {
                let field = p.path.first().ok_or("Missing member name")?;
                self.eval(base, object)
                    .map_err(|e| format!("Container for {field}: {e}"))?
                    .member(field)
                    .map_err(|e| format!("Member {field}: {e}"))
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
                Ok(Value::struct_value(kind, fields))
            }
            (0x5c | 0x5d | 0x62, _) => self
                .mutate_delegate(e, object)
                .map_err(|e| format!("Multicast assignment: {e}")),
            (0x61, [Operand::Name(name), Expr(destination), Expr(receiver)]) => {
                let target = self
                    .eval(receiver, object)
                    .map_err(|e| format!("Delegate target: {e}"))?;
                let addr = self
                    .address(destination, object)
                    .map_err(|e| format!("Delegate destination: {e}"))?;
                self.store_at(
                    addr,
                    Value::Struct(
                        "ScriptDelegate".into(),
                        vec![target, Value::Name(name.clone())],
                    ),
                )
                .map_err(|e| format!("Bind {name}: {e}"))?;
                Ok(Value::Void)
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
                if let (0x01, [Property(p)]) = (body.token, body.operands.as_slice()) {
                    let field = p.path.first().ok_or("Empty context property")?;
                    return object
                        .property_on(&receiver, field)
                        .map_err(|e| format!("Context property {field}: {e}"));
                }
                if let (0x20, [Operand::Object(index)]) = (target.token, target.operands.as_slice())
                    && *index < 0
                    && self.package.object(*index).is_ok_and(|n| {
                        n == "Default__GameplayStatics"
                            || (n.starts_with("Default__Kismet") && n.ends_with("Library"))
                    })
                {
                    return self
                        .eval(body, object)
                        .map_err(|e| format!("Static library context: {e}"));
                }
                let name = body
                    .call(self.package)
                    .map_err(|e| format!("Context method: {e}"))?
                    .ok_or("Expected context call")?;
                let mut args = Vec::new();
                let mut outputs = Vec::new();
                for (slot, arg) in body.operands.iter().skip(1).enumerate() {
                    let Expr(param) = arg else {
                        return Err(format!("Invalid {name} argument"));
                    };
                    if object.output_slots(name).contains(&slot) {
                        let address = self
                            .address(param, object)
                            .map_err(|e| format!("Context output {name}: {e}"))?;
                        outputs.push((slot, address));
                        args.push(Value::Void);
                        continue;
                    }
                    args.push(
                        self.eval(param, object)
                            .map_err(|e| format!("Context argument {name}: {e}"))?,
                    );
                }
                let result = object
                    .invoke_on(&receiver, name, &mut args)
                    .map_err(|e| format!("Receiver of {name}: {e}"))?;
                for (slot, addr) in outputs {
                    self.store_at(addr, std::mem::replace(&mut args[slot], Value::Void))
                        .map_err(|e| format!("Context output {name} pin {slot}: {e}"))?;
                }
                Ok(result)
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
            (0x2e | 0x52, [Operand::Object(index), Expr(src)]) => {
                let class = self
                    .package
                    .object(*index)
                    .map_err(|e| format!("Dynamic cast class: {e}"))?;
                let value = self
                    .eval(src, object)
                    .map_err(|e| format!("Cast input: {e}"))?;
                if object
                    .is_a(&value, class)
                    .map_err(|e| format!("Cast to {class}: {e}"))?
                {
                    Ok(value)
                } else {
                    Ok(Value::Object(0))
                }
            }
            (0x38, [Bytes([kind]), Expr(src)]) => {
                let v = self
                    .eval(src, object)
                    .map_err(|e| format!("Cast source: {e}"))?;
                match (*kind, v) {
                    (1 | 2 | 0x47, Value::Object(i)) => Ok(Value::Bool(i != 0)),
                    (1 | 2 | 0x47, Value::SelfObject | Value::ExternalObject(..)) => {
                        Ok(Value::Bool(true))
                    }
                    (3, Value::Double(n)) => Ok(Value::Float(n as f32)),
                    (4, Value::Float(n)) => Ok(Value::Double(n.into())),
                    (k, v) => Err(format!("Unsupported cast {k} from {v:?}")),
                }
            }
            (0x29, [Bytes([0])]) => Ok(Value::String(String::new())),
            (0x29, [Expr(source), Expr(key), Expr(namespace)])
            | (0x29, [Bytes([1]), Expr(source), Expr(key), Expr(namespace)]) => {
                let [Value::String(source), Value::String(_), Value::String(_)] = [
                    self.eval(source, object)
                        .map_err(|e| format!("Text source: {e}"))?,
                    self.eval(key, object)
                        .map_err(|e| format!("Text key: {e}"))?,
                    self.eval(namespace, object)
                        .map_err(|e| format!("Text namespace: {e}"))?,
                ] else {
                    return Err("Invalid localized string operands".into());
                };
                Ok(Value::String(source))
            }
            (0x63, [Operand::Object(signature), Expr(delegate), params @ ..]) => {
                let (0x01, [Property(field)]) = (delegate.token, delegate.operands.as_slice())
                else {
                    return Err("Expected an instance multicast delegate".into());
                };
                let name = field.path.first().ok_or("Empty multicast path")?;
                self.package
                    .object(*signature)
                    .map_err(|e| format!("Delegate signature: {e}"))?;
                let mut args = Vec::with_capacity(params.len());
                for operand in params {
                    let Expr(arg) = operand else {
                        return Err(format!("Invalid {name} parameter"));
                    };
                    args.push(
                        self.eval(arg, object)
                            .map_err(|e| format!("Multicast argument {name}: {e}"))?,
                    );
                }
                object
                    .broadcast(name, &args)
                    .map_err(|e| format!("Broadcast {name}: {e}"))?;
                Ok(Value::Void)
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
                let mut members = Vec::new();
                let mut destinations = Vec::new();
                let mut args = Vec::new();
                let legacy_array = self.package.summary.property_version() == 425
                    && name.starts_with("Array_")
                    && matches!(params.get(1),Some(Expr(arg)) if matches!((arg.token,arg.operands.as_slice()),(0x20,[Operand::Object(index)]) if *index>0 && self.package.exports.get(*index as usize-1).is_some_and(|p|self.package.object(p.class)==Ok("ArrayProperty"))));
                for (i, p) in params.iter().enumerate() {
                    if legacy_array && i == 1 {
                        continue;
                    }
                    let i = i - usize::from(legacy_array && i > 1);
                    let Expr(arg) = p else {
                        return Err(format!("Invalid argument {i} of {name}"));
                    };
                    let mode = self.parameter_mode(name, index, i, object);
                    if let Some(read) = mode {
                        if let Some(path) = Self::instance_destination(arg)
                            .map_err(|e| format!("Instance argument {i} of {name}: {e}"))?
                        {
                            args.push(if read {
                                self.eval(arg, object)
                                    .map_err(|e| format!("Read instance pin {i} of {name}: {e}"))?
                            } else {
                                Value::Void
                            });
                            members.push((i, path, read));
                            continue;
                        }
                        let addr = self
                            .address(arg, object)
                            .map_err(|e| format!("{name} argument {i} address: {e}"))?;
                        args.push(if read {
                            self.read_address(&addr)
                                .map_err(|e| format!("{name} argument {i}: {e}"))?
                        } else {
                            Value::Void
                        });
                        destinations.push((i, addr, read));
                    } else {
                        args.push(
                            self.eval(arg, object)
                                .map_err(|e| format!("{name} argument {i}: {e}"))?,
                        );
                    }
                }
                // Release the frame's share only after evaluating all aliased inputs.
                for (i, addr, read) in &destinations {
                    if *read
                        && addr.index.is_none()
                        && matches!(args[*i], Value::Array(_))
                        && let Some(current @ Value::Array(_)) = self.locals.remove(&addr.name)
                    {
                        args[*i] = current;
                    }
                }
                let result = if index.is_none() && object.redirects_virtual(name) {
                    object.invoke(name, &mut args)
                } else {
                    self.dispatch(object, name, index, &mut args)
                };
                for (i, path, read) in members {
                    if result.is_ok() || read {
                        object
                            .set_property(&path, std::mem::replace(&mut args[i], Value::Void))
                            .map_err(|e| format!("Write back {name} instance pin {i}: {e}"))?;
                    }
                }
                for (i, addr, read) in destinations {
                    if result.is_err() && !read {
                        continue;
                    }
                    self.store_at(addr, std::mem::replace(&mut args[i], Value::Void))
                        .map_err(|e| format!("Return {name} pin {i}: {e}"))?;
                }
                result.map_err(|err| format!("Invoke {name}: {err}"))
            }
            _ => Err(format!(
                "Unsupported VM expression {:#04x} at {}",
                e.token, e.offset
            )),
        }
    }
}
