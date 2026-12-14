use super::{FFrame, ScriptObject, Value};
use crate::script::{FExpression, Operand};
use std::sync::Arc;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FScriptArray {
    items: Arc<Vec<Value>>,
    initial: Option<Arc<Value>>,
}

impl Value {
    /// Match names through the comparison spelling used by Blueprint name pins.
    pub fn identical(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Name(a), Self::Name(b)) => a.eq_ignore_ascii_case(b),
            (Self::Struct(a, x), Self::Struct(b, y)) => {
                a == b && x.len() == y.len() && x.iter().zip(y).all(|(u, v)| u.identical(v))
            }
            (Self::Array(a), Self::Array(b)) => a.identical(b),
            _ => self == other,
        }
    }

    /// Construct the reset value for an observed array element.
    fn initialized(&self) -> Result<Self, String> {
        Ok(match self {
            Self::Int(_) => Self::Int(0),
            Self::Float(_) => Self::Float(0.),
            Self::Double(_) => Self::Double(0.),
            Self::Bool(_) => Self::Bool(false),
            Self::Name(_) => Self::Name("None".into()),
            Self::String(_) => Self::String(String::new()),
            Self::Rotator(_) => Self::Rotator([0.; 3]),
            Self::Vector3f(_) => Self::Vector3f([0.; 3]),
            Self::Quat(_) => Self::Quat(ue_core::transform::FQuat([0., 0., 0., 1.])),
            Self::Transform(_) => {
                Self::Transform(Box::new(ue_core::transform::FTransform::identity()))
            }
            Self::Vector(_) => Self::Vector([0.; 3]),
            Self::Vector2(_) => Self::Vector2([0.; 2]),
            Self::SelfObject | Self::Object(_) | Self::ExternalObject(..) | Self::Subsystem(_) => {
                Self::Object(0)
            }
            Self::Struct(name, fields) => Self::Struct(
                name.clone(),
                fields
                    .iter()
                    .map(Self::initialized)
                    .collect::<Result<_, _>>()
                    .map_err(|e| format!("Initialize {name}: {e}"))?,
            ),
            _ => return Err(format!("Invalid array element {self:?}")),
        })
    }
}

impl FScriptArray {
    /// Create storage for a serialized inner property before the first insertion.
    pub fn empty(kind: &str) -> Self {
        let value = match kind {
            "IntProperty" | "ByteProperty" | "EnumProperty" => Value::Int(0),
            "FloatProperty" => Value::Float(0.),
            "DoubleProperty" => Value::Double(0.),
            "BoolProperty" => Value::Bool(false),
            "StrProperty" => Value::String(String::new()),
            "NameProperty" => Value::Name("None".into()),
            "ClassProperty" | "ObjectProperty" => Value::Object(0),
            _ => return Self::default(),
        };
        Self {
            initial: Some(Arc::new(value)),
            ..Self::default()
        }
    }

    /// Compare element values independently of reserved capacity.
    pub fn identical(&self, other: &Self) -> bool {
        self.items.len() == other.items.len()
            && self
                .items
                .iter()
                .zip(other.values())
                .all(|(x, y)| x.identical(y))
    }

    /// Borrow elements without copying their backing store.
    pub fn values(&self) -> &[Value] {
        self.items.as_slice()
    }

    /// Reset an invalid output pin using the array's inner type.
    pub fn reset_value(&self) -> Result<Value, String> {
        self.initial
            .as_deref()
            .cloned()
            .ok_or_else(|| "Unknown array inner type".into())
    }

    /// Retain the inner type when rebuilding an existing array.
    pub fn clear(&mut self) {
        if let Some(items) = Arc::get_mut(&mut self.items) {
            items.clear()
        } else {
            self.items = Arc::default()
        }
    }

    /// Enforce the reflected inner type before detaching a shared array.
    fn bind(&mut self, value: &Value) -> Result<(), String> {
        if let Some(initial) = self.initial.as_deref() {
            let valid = match (initial, value) {
                (
                    Value::Object(_),
                    Value::ExternalObject(..) | Value::SelfObject | Value::Subsystem(_),
                ) => true,
                (Value::Struct(a, _), Value::Struct(b, _)) => a == b,
                _ => std::mem::discriminant(initial) == std::mem::discriminant(value),
            };
            if !valid {
                return Err(format!("Expected element like {initial:?}, got {value:?}"));
            }
        } else {
            self.initial = Some(Arc::new(
                value
                    .initialized()
                    .map_err(|e| format!("Bind array: {e}"))?,
            ));
        }
        Ok(())
    }

    /// Limit allocations requested by untrusted script indices.
    fn writable(&mut self, size: usize) -> Result<&mut Vec<Value>, String> {
        if size > 1_000_000 {
            return Err(format!("VM array size limit exceeded: {size}"));
        }
        let items = Arc::make_mut(&mut self.items);
        items
            .try_reserve(size.saturating_sub(items.len()))
            .map_err(|e| format!("Reserve {size} script values: {e}"))?;
        Ok(items)
    }

    /// Insert at a checked position, including the one-past-the-end slot.
    pub fn insert(&mut self, index: usize, value: Value) -> Result<(), String> {
        if index > self.items.len() {
            return Err(format!("Insert outside array at {index}"));
        }
        self.bind(&value)
            .map_err(|e| format!("Insert {index}: {e}"))?;
        self.writable(self.items.len() + 1)
            .map_err(|e| format!("Grow array: {e}"))?
            .insert(index, value);
        Ok(())
    }

    /// Append a compatible snapshot, allowing the source and target to alias.
    pub fn append(&mut self, source: &Self) -> Result<(), String> {
        if let Some(item) = source.items.first() {
            self.bind(item).map_err(|e| format!("Append array: {e}"))?;
            self.writable(self.items.len() + source.items.len())
                .map_err(|e| format!("Append storage: {e}"))?
                .extend_from_slice(source.values());
        }
        Ok(())
    }

    /// Grow with fresh defaults or release elements from the tail.
    pub fn resize(&mut self, size: usize) -> Result<(), String> {
        if size > self.items.len() {
            let value = self
                .reset_value()
                .map_err(|e| format!("Resize to {size}: {e}"))?;
            self.writable(size)
                .map_err(|e| format!("Resize storage: {e}"))?
                .resize(size, value);
        } else if size < self.items.len() {
            Arc::make_mut(&mut self.items).truncate(size);
        }
        Ok(())
    }

    /// Write a reference or expand the tail for a size-to-fit Set node.
    pub fn set(&mut self, index: usize, value: Value, grow: bool) -> Result<(), String> {
        if index >= self.items.len() && !grow {
            return Err(format!("Write outside array at {index}"));
        }
        self.bind(&value).map_err(|e| format!("Set {index}: {e}"))?;
        if index >= self.items.len() {
            self.resize(index.saturating_add(1))
                .map_err(|e| format!("Expand for {index}: {e}"))?;
        }
        Arc::make_mut(&mut self.items)[index] = value;
        Ok(())
    }

    /// Delete an indexed element without changing the relative order.
    pub fn remove(&mut self, index: usize) -> bool {
        if index >= self.items.len() {
            return false;
        }
        Arc::make_mut(&mut self.items).remove(index);
        true
    }

    /// Delete every match in a single pass.
    pub fn remove_item(&mut self, item: &Value) -> bool {
        let before = self.items.len();
        Arc::make_mut(&mut self.items).retain(|v| !v.identical(item));
        self.items.len() != before
    }

    /// Swap two valid elements in place.
    pub fn swap(&mut self, a: usize, b: usize) -> bool {
        if a.max(b) >= self.items.len() {
            return false;
        }
        Arc::make_mut(&mut self.items).swap(a, b);
        true
    }

    /// Reverse the current value without changing snapshots held by other pins.
    pub fn reverse(&mut self) {
        Arc::make_mut(&mut self.items).reverse()
    }
}

pub(super) struct Address {
    pub name: String,
    pub index: Option<usize>,
    fields: Vec<String>,
}

impl FFrame<'_> {
    /// Resolve the destination before evaluating the right hand side.
    pub(super) fn address(
        &mut self,
        e: &FExpression<'_>,
        object: &mut impl ScriptObject,
    ) -> Result<Address, String> {
        if let (0x42, [Operand::Property(p), Operand::Expr(parent)]) =
            (e.token, e.operands.as_slice())
        {
            let mut addr = self
                .address(parent, object)
                .map_err(|e| format!("Member destination: {e}"))?;
            addr.fields
                .push(p.path.first().ok_or("Missing member path")?.clone());
            return Ok(addr);
        }
        let (base, index) = match (e.token, e.operands.as_slice()) {
            (0x6b, [Operand::Expr(base), Operand::Expr(sub)]) => {
                let index = self
                    .array_index(sub, object)
                    .map_err(|e| format!("Destination subscript: {e}"))?;
                (base, Some(index))
            }
            _ => (e, None),
        };
        let (0x00 | 0x48, [Operand::Property(p)]) = (base.token, base.operands.as_slice()) else {
            return Err(format!("Unsupported target at {}", base.offset));
        };
        Ok(Address {
            name: p.path.first().ok_or("Missing destination name")?.clone(),
            index,
            fields: Vec::new(),
        })
    }

    /// Resolve a checked signed Blueprint subscript.
    fn array_index(
        &mut self,
        sub: &FExpression<'_>,
        object: &mut impl ScriptObject,
    ) -> Result<usize, String> {
        let Value::Int(i) = self
            .eval(sub, object)
            .map_err(|e| format!("Array index: {e}"))?
        else {
            return Err("Expected an integer index".into());
        };
        usize::try_from(i).map_err(|e| format!("Negative subscript {i}: {e}"))
    }

    /// Read a local or copy a single referenced element.
    pub(super) fn read_address(&self, addr: &Address) -> Result<Value, String> {
        let value = self
            .locals
            .get(&addr.name)
            .ok_or_else(|| format!("Uninitialized {}", addr.name))?;
        let item = if let Some(index) = addr.index {
            let Value::Array(array) = value else {
                return Err(format!("{} is not an array", addr.name));
            };
            array
                .values()
                .get(index)
                .ok_or_else(|| format!("Invalid index {index} in {}", addr.name))?
        } else {
            value
        };
        let mut output = item.clone();
        for field in &addr.fields {
            output = output
                .member(field)
                .map_err(|e| format!("Read {}.{field}: {e}", addr.name))?;
        }
        Ok(output)
    }

    /// Commit through a local pin or a by-reference array element.
    pub(super) fn store_at(&mut self, addr: Address, value: Value) -> Result<(), String> {
        if !addr.fields.is_empty() {
            let current = self
                .locals
                .get_mut(&addr.name)
                .ok_or_else(|| format!("Unknown {}", addr.name))?;
            let target = if let Some(i) = addr.index {
                let Value::Array(a) = current else {
                    return Err(format!("Expected array {}", addr.name));
                };
                Arc::make_mut(&mut a.items)
                    .get_mut(i)
                    .ok_or_else(|| format!("Missing {}[{i}]", addr.name))?
            } else {
                current
            };
            return target
                .write_member(&addr.fields, value)
                .map_err(|e| format!("Store {} member: {e}", addr.name));
        }
        if let Some(index) = addr.index {
            let Some(Value::Array(a)) = self.locals.get_mut(&addr.name) else {
                return Err(format!("Expected array {}", addr.name));
            };
            a.set(index, value, false)
                .map_err(|e| format!("Store {}: {e}", addr.name))
        } else {
            self.locals.insert(addr.name, value);
            Ok(())
        }
    }

    /// Materialize a constant array and verify the serialized element count.
    pub(super) fn array_const(
        &mut self,
        count: &[u8],
        values: &[Operand<'_>],
        object: &mut impl ScriptObject,
    ) -> Result<Value, String> {
        let n = i32::from_le_bytes(count.try_into().map_err(|e| format!("Array count: {e}"))?);
        if usize::try_from(n) != Ok(values.len()) {
            return Err(format!(
                "Array literal declares {n} elements, found {}",
                values.len()
            ));
        }
        let mut a = FScriptArray::default();
        for (i, op) in values.iter().enumerate() {
            let Operand::Expr(expr) = op else {
                return Err(format!("Missing element {i}"));
            };
            let value = self
                .eval(expr, object)
                .map_err(|e| format!("Literal {i}: {e}"))?;
            a.insert(i, value)
                .map_err(|e| format!("Array constant: {e}"))?;
        }
        Ok(Value::Array(a))
    }

    /// Rebuild the destination as each initializer runs in the current frame.
    pub(super) fn set_array(
        &mut self,
        dest: &FExpression<'_>,
        values: &[Operand<'_>],
        object: &mut impl ScriptObject,
    ) -> Result<Value, String> {
        let addr = self
            .address(dest, object)
            .map_err(|e| format!("Set array: {e}"))?;
        if addr.index.is_some() || !addr.fields.is_empty() {
            return Err("Nested array destination".into());
        }
        let name = addr.name;
        let Value::Array(array) = self
            .locals
            .entry(name.clone())
            .or_insert_with(|| Value::Array(FScriptArray::default()))
        else {
            return Err(format!("Expected array {name}"));
        };
        array.clear();
        for (i, op) in values.iter().enumerate() {
            let Operand::Expr(expr) = op else {
                return Err(format!("Invalid initializer {i}"));
            };
            let value = self
                .eval(expr, object)
                .map_err(|e| format!("Initialize {name}[{i}]: {e}"))?;
            let Some(Value::Array(array)) = self.locals.get_mut(&name) else {
                return Err(format!("Lost array {name}"));
            };
            array
                .insert(i, value)
                .map_err(|e| format!("Populate {name}: {e}"))?;
        }
        Ok(Value::Void)
    }
}
