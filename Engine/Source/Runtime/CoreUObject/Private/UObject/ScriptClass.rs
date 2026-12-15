use super::{FFrame, ScriptObject, Value};
use crate::{UFunction, package::FPackage, script::FScript};
use std::collections::BTreeMap;

pub struct FGeneratedClassData {
    pub package_name: String,
    pub bytes: Vec<u8>,
    pub package: FPackage,
    pub owner: i32,
}

impl FGeneratedClassData {
    /// Locate the most-derived implementation in a parent-first generated class hierarchy.
    pub fn event_owner<'a>(layers: &'a [Self], name: &str) -> Result<&'a Self, String> {
        for layer in layers.iter().rev() {
            for export in &layer.package.exports {
                if export.outer == layer.owner
                    && export.name.eq_ignore_ascii_case(name)
                    && layer
                        .package
                        .object(export.class)
                        .map_err(|e| format!("Event class {name}: {e}"))?
                        == "Function"
                {
                    return Ok(layer);
                }
            }
        }
        Err(format!("No generated implementation of {name}"))
    }

    /// Preserve the originating package of inherited object properties across script frames.
    pub fn defaults_for(&self, target: &FPackage) -> Result<BTreeMap<String, Value>, String> {
        let mut values = self
            .package
            .class_defaults(&self.bytes, self.owner)
            .map_err(|e| format!("Class {} defaults: {e}", self.owner))?;
        if !std::ptr::eq(&self.package, target) {
            for value in values.values_mut() {
                if let Value::Object(id) = *value
                    && id != 0
                {
                    let name = self
                        .package
                        .object(id)
                        .map_err(|e| format!("Inherited object {id}: {e}"))?;
                    let package = if id < 0 {
                        self.package
                            .imported_package(id)
                            .map_err(|e| format!("Inherited import {id}: {e}"))?
                            .ok_or("Missing inherited import")?
                    } else {
                        self.package_name.as_str()
                    };
                    *value = Value::ExternalObject(package.to_owned(), name.to_owned());
                }
            }
        }
        Ok(values)
    }
}

pub struct FScriptClass<'a> {
    package: &'a FPackage,
    functions: BTreeMap<i32, (UFunction<'a>, FScript<'a>)>,
    names: BTreeMap<String, i32>,
}

#[derive(Default)]
pub struct FPersistentUberGraphFrame {
    fields: BTreeMap<i32, BTreeMap<String, Value>>,
}

impl<'a> FScriptClass<'a> {
    /// Link all generated functions belonging to one class under their original package indices.
    pub fn load(package: &'a FPackage, bytes: &'a [u8], owner: i32) -> Result<Self, String> {
        let mut functions = BTreeMap::new();
        let mut names = BTreeMap::new();
        for (index, export) in package.exports.iter().enumerate() {
            if export.outer != owner
                || package
                    .object(export.class)
                    .map_err(|e| format!("Resolve function type: {e}"))?
                    != "Function"
            {
                continue;
            }
            let id = i32::try_from(index + 1).map_err(|e| format!("Function table index: {e}"))?;
            let f = UFunction::read(bytes, package, export)
                .map_err(|e| format!("Read {}: {e}", export.name))?;
            let script = f
                .bytecode(package)
                .map_err(|e| format!("Link {}: {e}", f.name))?;
            if names.insert(f.name.to_ascii_lowercase(), id).is_some() {
                return Err(format!("Repeated method {}", f.name));
            }
            functions.insert(id, (f, script));
        }
        Ok(Self {
            package,
            functions,
            names,
        })
    }

    /// Test a local class layer without following inherited implementations.
    pub fn implements(&self, name: &str) -> bool {
        self.names.contains_key(&name.to_ascii_lowercase())
    }

    /// Execute a named entry and keep persistent frame storage on the receiver across events.
    pub fn process_event(
        &self,
        name: &str,
        args: &[Value],
        receiver: &mut impl ScriptObject,
        persistent: &mut FPersistentUberGraphFrame,
    ) -> Result<Value, String> {
        self.invoke_event(name, args, None, receiver, persistent)
            .map_err(|e| format!("ProcessEvent: {e}"))
    }

    /// Write Blueprint output pins back to caller-owned argument slots.
    pub fn process_event_mut(
        &self,
        name: &str,
        args: &mut [Value],
        receiver: &mut impl ScriptObject,
        persistent: &mut FPersistentUberGraphFrame,
    ) -> Result<Value, String> {
        let inputs = args.to_vec();
        self.invoke_event(name, &inputs, Some(args), receiver, persistent)
            .map_err(|e| format!("Mutable event {name}: {e}"))
    }

    /// Bind the entry frame, execute the script, and preserve per-instance graph state.
    fn invoke_event(
        &self,
        name: &str,
        args: &[Value],
        outputs: Option<&mut [Value]>,
        receiver: &mut impl ScriptObject,
        persistent: &mut FPersistentUberGraphFrame,
    ) -> Result<Value, String> {
        let id = *self
            .names
            .get(&name.to_ascii_lowercase())
            .ok_or_else(|| format!("No method {name}"))?;
        let (function, script) = self.functions.get(&id).ok_or("Missing method body")?;
        let mut frame =
            FFrame::new(self.package, function, args).map_err(|e| format!("Bind {name}: {e}"))?;
        frame.class = Some(self);
        frame.persistent = std::mem::take(persistent);
        frame.restore(id);
        let result = frame.execute(script, receiver).and_then(|result| {
            if let Some(outputs) = outputs {
                frame
                    .copy_outputs(function, outputs)
                    .map_err(|e| format!("Event outputs: {e}"))?;
            }
            Ok(result)
        });
        frame.save(id);
        *persistent = frame.persistent;
        result.map_err(|e| format!("Event {name}: {e}"))
    }
}

impl FFrame<'_> {
    /// Copy only non-return out parameters in the reflected function's pin order.
    fn copy_outputs(&self, function: &UFunction<'_>, args: &mut [Value]) -> Result<(), String> {
        for (p, arg) in function
            .properties
            .iter()
            .filter(|p| p.is_parameter() && p.flags & 0x400 == 0)
            .zip(args)
        {
            if p.flags & 0x100 != 0 {
                *arg = self
                    .locals
                    .get(&p.name)
                    .cloned()
                    .ok_or_else(|| format!("Unassigned output {}.{}", function.name, p.name))?;
            }
        }
        Ok(())
    }

    /// Recognize generated event graphs predating FUNC_UbergraphFunction.
    fn is_graph(&self, function: &UFunction<'_>) -> bool {
        function.flags & 0x8000 != 0
            || (matches!(
                self.package.summary.property_version(),
                425 | 498 | 506 | 510
            ) && function.name.starts_with("ExecuteUbergraph_"))
    }

    /// Restore saved locals while allowing this invocation's arguments to take precedence.
    fn restore(&mut self, id: i32) {
        if let Some(mut fields) = self.persistent.fields.remove(&id) {
            fields.append(&mut self.locals);
            self.locals = fields;
        }
        if let Some((graph, _)) = self.class.and_then(|class| class.functions.get(&id))
            && self.is_graph(graph)
        {
            for field in &graph.properties {
                if !field.is_parameter()
                    && field.kind == "BoolProperty"
                    && !self.locals.contains_key(&field.name)
                {
                    self.locals.insert(field.name.clone(), Value::Bool(false));
                }
            }
        }
    }

    /// Preserve the generated event graph's locals after the frame unwinds.
    fn save(&mut self, id: i32) {
        if self
            .class
            .and_then(|c| c.functions.get(&id))
            .is_some_and(|(f, _)| self.is_graph(f))
        {
            self.persistent
                .fields
                .insert(id, std::mem::take(&mut self.locals));
        }
    }

    /// Write a value to a declared property of the destination event graph.
    pub(super) fn assign_graph(
        &mut self,
        owner: i32,
        name: &str,
        value: Value,
    ) -> Result<(), String> {
        let (f, _) = self
            .class
            .and_then(|c| c.functions.get(&owner))
            .ok_or_else(|| format!("Missing event graph {owner}"))?;
        if !self.is_graph(f) || !f.properties.iter().any(|p| p.name == name) {
            return Err(format!("Unknown event graph property {}.{name}", f.name));
        }
        self.persistent
            .fields
            .entry(owner)
            .or_default()
            .insert(name.into(), value);
        Ok(())
    }

    /// Return whether a writable argument needs its incoming value.
    pub(super) fn parameter_mode(
        &self,
        name: &str,
        index: Option<i32>,
        slot: usize,
        object: &impl ScriptObject,
    ) -> Option<bool> {
        let target = self.class.and_then(|class| {
            let id = index.or_else(|| class.names.get(&name.to_ascii_lowercase()).copied())?;
            class.functions.get(&id)
        });
        if let Some((function, _)) = target {
            let p = function
                .properties
                .iter()
                .filter(|p| p.is_parameter() && p.flags & 0x400 == 0)
                .nth(slot)?;
            return (p.flags & 0x102 == 0x100).then_some(p.flags & 0x08000000 != 0);
        }
        if object.reference_slots(name).contains(&slot) {
            return Some(true);
        }
        object.output_slots(name).contains(&slot).then_some(false)
    }

    /// Select direct or virtual script dispatch before invoking the receiver's native bindings.
    pub(super) fn dispatch(
        &mut self,
        object: &mut impl ScriptObject,
        name: &str,
        index: Option<i32>,
        args: &mut [Value],
    ) -> Result<Value, String> {
        let target = self.class.and_then(|class| {
            let id = match index {
                Some(i) => i,
                None => *class.names.get(&name.to_ascii_lowercase())?,
            };
            class.functions.get(&id).map(|pair| (id, pair))
        });
        let Some((id, (function, script))) = target else {
            if index.is_some_and(|i| i > 0) {
                return Err(format!("Unlinked local function {name}"));
            }
            if let Some(import) = index
                .filter(|i| *i < 0)
                .and_then(|i| self.package.imports.get(i.unsigned_abs() as usize - 1))
                && import.outer != 0
                && import.class_name == "Function"
            {
                let owner = self
                    .package
                    .object(import.outer)
                    .map_err(|e| format!("Import owner of {name}: {e}"))?;
                return object
                    .invoke_import(owner, name, args)
                    .map_err(|e| format!("Imported call {owner}.{name}: {e}"));
            }
            return object
                .invoke(name, args)
                .map_err(|e| format!("Native {name}: {e}"));
        };
        if self.depth >= 48 {
            return Err(format!("Script recursion limit at {name}"));
        }
        let mut child =
            FFrame::new(self.package, function, args).map_err(|e| format!("Bind {name}: {e}"))?;
        child.depth = self.depth + 1;
        child.class = self.class;
        child.remaining = self.remaining;
        child.persistent = std::mem::take(&mut self.persistent);
        child.restore(id);
        let value = child.execute(script, object).and_then(|result| {
            child
                .copy_outputs(function, args)
                .map_err(|e| format!("Call outputs: {e}"))?;
            Ok(result)
        });
        child.save(id);
        self.remaining = child.remaining;
        self.persistent = child.persistent;
        value.map_err(|e| format!("Script call {name}: {e}"))
    }
}
