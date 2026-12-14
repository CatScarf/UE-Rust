use super::{FFrame, ScriptObject, Value};
use crate::{UFunction, package::FPackage, script::FScript};
use std::collections::BTreeMap;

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

    /// Execute a named entry and keep persistent frame storage on the receiver across events.
    pub fn process_event(
        &self,
        name: &str,
        args: &[Value],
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
        let result = frame.execute(script, receiver);
        frame.save(id);
        *persistent = frame.persistent;
        result.map_err(|e| format!("Event {name}: {e}"))
    }
}

impl FFrame<'_> {
    /// Restore saved locals while allowing this invocation's arguments to take precedence.
    fn restore(&mut self, id: i32) {
        if let Some(mut fields) = self.persistent.fields.remove(&id) {
            fields.append(&mut self.locals);
            self.locals = fields;
        }
    }

    /// Preserve the generated event graph's locals after the frame unwinds.
    fn save(&mut self, id: i32) {
        if self
            .class
            .and_then(|c| c.functions.get(&id))
            .is_some_and(|(f, _)| f.flags & 0x8000 != 0)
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
        if f.flags & 0x8000 == 0 || !f.properties.iter().any(|p| p.name == name) {
            return Err(format!("Unknown event graph property {}.{name}", f.name));
        }
        self.persistent
            .fields
            .entry(owner)
            .or_default()
            .insert(name.into(), value);
        Ok(())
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
        let value = child.execute(script, object);
        child.save(id);
        self.remaining = child.remaining;
        self.persistent = child.persistent;
        value.map_err(|e| format!("Script call {name}: {e}"))
    }
}
