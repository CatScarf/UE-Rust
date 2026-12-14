use crate::UInputMappingContext;
use core_uobject::{
    frame::{FScriptClass, ScriptObject, Value},
    package::FPackage,
};
use std::{collections::BTreeMap, path::Path};

pub struct UEnhancedInputLocalPlayerSubsystem<'a> {
    package: &'a FPackage,
    properties: BTreeMap<String, Value>,
    pending: BTreeMap<i32, (String, i32)>,
    contexts: Vec<(i32, i32)>,
    local: bool,
}

impl UEnhancedInputLocalPlayerSubsystem<'_> {
    /// Execute the local controller's startup graph and resume its next-frame latent actions.
    pub fn startup(
        content: &Path,
        bytes: &[u8],
        package: &FPackage,
        owner: i32,
    ) -> Result<UInputMappingContext, String> {
        let class = FScriptClass::load(package, bytes, owner)
            .map_err(|e| format!("Controller linkage: {e}"))?;
        let properties = package
            .class_defaults(bytes, owner)
            .map_err(|e| format!("Controller defaults: {e}"))?;
        let mut controller = UEnhancedInputLocalPlayerSubsystem {
            package,
            properties,
            pending: BTreeMap::new(),
            contexts: Vec::new(),
            local: true,
        };
        let mut frame = Default::default();
        class
            .process_event("ReceiveBeginPlay", &[], &mut controller, &mut frame)
            .map_err(|e| format!("Controller BeginPlay: {e}"))?;
        for (_, (method, link)) in std::mem::take(&mut controller.pending) {
            class
                .process_event(&method, &[Value::Int(link)], &mut controller, &mut frame)
                .map_err(|e| format!("Resume {method} at {link}: {e}"))?;
        }
        if !controller.pending.is_empty() {
            return Err("Controller startup requires additional latent frames".into());
        }
        controller
            .rebuild_control_mappings(content)
            .map_err(|e| format!("Local player mappings: {e}"))
    }

    /// Merge active contexts in priority order and share action state across contexts.
    fn rebuild_control_mappings(&mut self, content: &Path) -> Result<UInputMappingContext, String> {
        self.contexts
            .sort_by_key(|(_, priority)| std::cmp::Reverse(*priority));
        let mut context = UInputMappingContext::default();
        let mut consumed = std::collections::BTreeSet::new();
        for &(id, _) in &self.contexts {
            let path = self
                .package
                .imported_package(id)
                .map_err(|e| format!("Context import {id}: {e}"))?
                .ok_or("Null input context")?;
            let relative = path
                .strip_prefix("/Game/")
                .ok_or_else(|| format!("Unsupported context mount {path}"))?;
            if relative.is_empty()
                || relative.starts_with('/')
                || relative.contains(['.', '\\', ':'])
            {
                return Err(format!("Invalid context {path}"));
            }
            let loaded =
                UInputMappingContext::load(&content.join(relative).with_extension("uasset"))
                    .map_err(|e| format!("Load {path}: {e}"))?;
            let mut remap = Vec::new();
            for action in loaded.actions {
                let index = if let Some(i) = context
                    .actions
                    .iter()
                    .position(|a| a.package == action.package && a.name == action.name)
                {
                    i
                } else {
                    context.actions.push(action);
                    context.actions.len() - 1
                };
                remap.push(index);
            }
            let mut claimed = Vec::new();
            for mut mapping in loaded.mappings {
                let key = mapping.key.to_ascii_lowercase();
                if consumed.contains(&key) {
                    continue;
                }
                mapping.action = remap[mapping.action];
                if context.actions[mapping.action].consume_input {
                    claimed.push(key)
                }
                context.mappings.push(mapping);
            }
            consumed.extend(claimed);
        }
        Ok(context)
    }
}

impl ScriptObject for UEnhancedInputLocalPlayerSubsystem<'_> {
    const OUTPUTS: &'static [(&'static str, &'static [usize])] = &[];

    /// Read a controller property after applying the class default object.
    fn property(&self, name: &str) -> Result<Value, String> {
        self.properties
            .get(name)
            .cloned()
            .ok_or_else(|| format!("Missing controller property {name}"))
    }

    /// Route explicit interface calls to the selected local player subsystem.
    fn invoke_on(
        &mut self,
        target: &Value,
        name: &str,
        args: &mut [Value],
    ) -> Result<Value, String> {
        match (target, name, &*args) {
            (
                Value::Subsystem(_),
                "AddMappingContext",
                [
                    Value::Object(id),
                    Value::Int(priority),
                    Value::Struct(kind, _),
                ],
            ) if kind == "ModifyContextOptions" => {
                if *id != 0 {
                    self.contexts.retain(|(index, _)| index != id);
                    self.contexts.push((*id, *priority));
                }
                Ok(Value::Void)
            }
            (Value::SelfObject, _, _) => self
                .invoke(name, args)
                .map_err(|e| format!("Controller {name}: {e}")),
            _ => Err(format!("Unknown context {target:?}.{name} {args:?}")),
        }
    }

    /// Dispatch controller, platform and latent library calls for the local player.
    fn invoke(&mut self, name: &str, args: &mut [Value]) -> Result<Value, String> {
        match (name, &*args) {
            ("IsLocalPlayerController", []) => Ok(Value::Bool(self.local)),
            ("GetPlatformName", []) => Ok(Value::String(
                match std::env::consts::OS {
                    "windows" => "Windows",
                    "macos" => "Mac",
                    "linux" => "Linux",
                    os => os,
                }
                .to_owned(),
            )),
            ("NotEqual_StriStri", [Value::String(a), Value::String(b)]) => {
                Ok(Value::Bool(!a.eq_ignore_ascii_case(b)))
            }
            ("GetLocalPlayerSubsystem", [Value::SelfObject, Value::Object(class)]) => {
                let kind = self
                    .package
                    .object(*class)
                    .map_err(|e| format!("Local subsystem type: {e}"))?;
                if kind != "EnhancedInputLocalPlayerSubsystem" {
                    return Err(format!("Unknown subsystem {kind}"));
                }
                Ok(if self.local {
                    Value::Subsystem(*class)
                } else {
                    Value::Object(0)
                })
            }
            ("DelayUntilNextFrame", [Value::SelfObject, Value::Struct(kind, fields)])
                if kind == "LatentActionInfo" =>
            {
                let [
                    Value::Int(link),
                    Value::Int(uuid),
                    Value::Name(method),
                    Value::SelfObject,
                ] = fields.as_slice()
                else {
                    return Err(format!("Invalid latent info {fields:?}"));
                };
                self.pending
                    .entry(*uuid)
                    .or_insert_with(|| (method.clone(), *link));
                Ok(Value::Void)
            }
            _ => Err(format!("Unknown controller call {name} {args:?}")),
        }
    }
}
