use crate::UInputMappingContext;
use core_uobject::{
    frame::{FScriptClass, ScriptObject, Value},
    package::FPackage,
};
use std::{collections::BTreeMap, path::Path};

pub struct UEnhancedInputLocalPlayerSubsystem<'a> {
    package: &'a FPackage,
    properties: BTreeMap<String, Value>,
    dirty: bool,
    contexts: Vec<(String, i32)>,
    local: bool,
    player: ue_engine::pawn::APlayerController,
}

pub struct FPlayerControllerScript<'a> {
    delegates: Vec<crate::FBlueprintEnhancedInputActionBinding>,
    class: FScriptClass<'a>,
    frame: ue_engine::latent::FLatentScriptFrame,
    controller: UEnhancedInputLocalPlayerSubsystem<'a>,
    content: &'a Path,
}

impl<'a> FPlayerControllerScript<'a> {
    /// Retain the most-derived controller graph and its inherited defaults for play.
    pub fn bind(
        content: &'a Path,
        layers: &'a [core_uobject::frame::FGeneratedClassData],
    ) -> Result<Self, String> {
        let source =
            core_uobject::frame::FGeneratedClassData::event_owner(layers, "ReceiveBeginPlay")
                .map_err(|e| format!("Controller event: {e}"))?;
        let mut properties = BTreeMap::new();
        for layer in layers {
            properties.extend(
                layer
                    .defaults_for(&source.package)
                    .map_err(|e| format!("Controller defaults in {}: {e}", layer.package_name))?,
            );
        }
        Self::begin_play(
            content,
            &source.bytes,
            &source.package,
            source.owner,
            properties,
        )
        .map_err(|e| format!("Inherited BeginPlay: {e}"))
    }

    /// Execute BeginPlay while retaining deferred actions in the owning script instance.
    fn begin_play(
        content: &'a Path,
        bytes: &'a [u8],
        package: &'a FPackage,
        owner: i32,
        properties: BTreeMap<String, Value>,
    ) -> Result<Self, String> {
        let class = FScriptClass::load(package, bytes, owner)
            .map_err(|e| format!("Controller linkage: {e}"))?;
        let mut controller = UEnhancedInputLocalPlayerSubsystem {
            package,
            properties,
            dirty: true,
            contexts: Vec::new(),
            local: true,
            player: Default::default(),
        };
        let mut frame = ue_engine::latent::FLatentScriptFrame::default();
        frame
            .process_event(&class, "ReceiveBeginPlay", &[], &mut controller)
            .map_err(|e| format!("Controller BeginPlay: {e}"))?;
        let delegates = crate::UEnhancedInputActionDelegateBinding::load(bytes, package)
            .map_err(|e| format!("Controller delegates: {e}"))?
            .into_iter()
            .filter(|b| b.owner == owner)
            .flat_map(|b| b.bindings)
            .collect();
        Ok(Self {
            delegates,
            class,
            frame,
            controller,
            content,
        })
    }

    /// Return the native state owned by this generated controller.
    pub fn player(&mut self) -> &mut ue_engine::pawn::APlayerController {
        &mut self.controller.player
    }

    /// Resolve cursor visibility after construction and script updates.
    pub fn show_cursor(&self) -> bool {
        matches!(
            self.controller.properties.get("bShowMouseCursor"),
            Some(Value::Bool(true) | Value::Bit(_, true))
        )
    }

    /// Execute controller events before forwarding input to the possessed pawn.
    pub fn dispatch(
        &mut self,
        action: &str,
        instance: crate::FInputActionInstance,
    ) -> Result<usize, String> {
        crate::delegates::dispatch_bindings(
            &self.delegates,
            &self.class,
            &mut self.frame,
            &mut self.controller,
            action,
            instance,
        )
        .map_err(|e| format!("Controller action {action}: {e}"))
    }

    /// Publish a new mapping table only after the graph changes the active contexts.
    pub fn take_mappings(&mut self) -> Result<Option<UInputMappingContext>, String> {
        if !self.controller.dirty {
            return Ok(None);
        }
        let mappings = self
            .controller
            .rebuild_control_mappings(self.content)
            .map_err(|e| format!("Local mappings: {e}"))?;
        self.controller.dirty = false;
        Ok(Some(mappings))
    }

    /// Run controller continuations before physical input is consumed this frame.
    pub fn tick(&mut self, delta: f32) -> Result<Option<UInputMappingContext>, String> {
        self.frame
            .tick(&self.class, &mut self.controller, delta)
            .map_err(|e| format!("Controller continuation: {e}"))?;
        self.take_mappings()
            .map_err(|e| format!("Refresh input contexts: {e}"))
    }

    /// Produce the first frame snapshot for noninteractive package inspection.
    fn snapshot(mut self) -> Result<UInputMappingContext, String> {
        let context = self
            .tick(0.)
            .map_err(|e| format!("Initial controller tick: {e}"))?
            .ok_or("No initial mapping table")?;
        if self.frame.pending_count() != 0 {
            return Err("Input inspection requires additional simulation frames".into());
        }
        Ok(context)
    }
}

impl UEnhancedInputLocalPlayerSubsystem<'_> {
    /// Inspect the first frame of an inherited controller.
    pub fn startup_hierarchy(
        content: &Path,
        layers: &[core_uobject::frame::FGeneratedClassData],
    ) -> Result<UInputMappingContext, String> {
        FPlayerControllerScript::bind(content, layers)
            .map_err(|e| format!("Bind controller: {e}"))?
            .snapshot()
            .map_err(|e| format!("Controller snapshot: {e}"))
    }

    /// Inspect the first frame of a standalone controller package.
    pub fn startup(
        content: &Path,
        bytes: &[u8],
        package: &FPackage,
        owner: i32,
    ) -> Result<UInputMappingContext, String> {
        let properties = package
            .class_defaults(bytes, owner)
            .map_err(|e| format!("Controller defaults: {e}"))?;
        FPlayerControllerScript::begin_play(content, bytes, package, owner, properties)
            .map_err(|e| format!("Controller startup: {e}"))?
            .snapshot()
            .map_err(|e| format!("Controller mappings: {e}"))
    }

    /// Resolve a context loaded by the current graph or inherited from another package.
    fn context_path(&self, value: &Value) -> Result<Option<String>, String> {
        match value {
            Value::Object(0) => Ok(None),
            Value::Object(id) => self
                .package
                .imported_package(*id)
                .map(|path| path.map(str::to_owned))
                .map_err(|e| format!("Context import {id}: {e}")),
            Value::ExternalObject(path, _) => Ok(Some(path.clone())),
            _ => Err(format!("Invalid mapping context {value:?}")),
        }
    }

    /// Merge active contexts in priority order and share action state across contexts.
    fn rebuild_control_mappings(&mut self, content: &Path) -> Result<UInputMappingContext, String> {
        UInputMappingContext::merge(content, &mut self.contexts)
            .map_err(|e| format!("Merge controller contexts: {e}"))
    }
}

impl UInputMappingContext {
    /// Resolve priority and key consumption for both actor and controller contexts.
    pub(crate) fn merge(content: &Path, contexts: &mut [(String, i32)]) -> Result<Self, String> {
        contexts.sort_by_key(|(_, priority)| std::cmp::Reverse(*priority));
        let mut context = UInputMappingContext::default();
        let mut consumed = std::collections::BTreeSet::new();
        for (path, _) in contexts.iter() {
            let file = ue_core::paths::FPaths::game_asset(content, path)
                .map_err(|e| format!("Context package: {e}"))?;
            let loaded = UInputMappingContext::load_mounted(content, &file)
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
    const OUTPUTS: &'static [(&'static str, &'static [usize])] =
        ue_engine::pawn::APlayerController::OUTPUTS;

    /// Persist generated fields across action events and latent continuations.
    fn set_property(&mut self, path: &[&str], value: Value) -> Result<(), String> {
        let [field] = path else {
            return Err(format!("Unsupported nested field {path:?}"));
        };
        self.properties.insert((*field).into(), value);
        Ok(())
    }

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
                [context, Value::Int(priority), Value::Struct(kind, _)],
            ) if kind == "ModifyContextOptions" => {
                let Some(path) = self
                    .context_path(context)
                    .map_err(|e| format!("Add mapping: {e}"))?
                else {
                    return Ok(Value::Void);
                };
                if let Some((_, current)) = self
                    .contexts
                    .iter_mut()
                    .find(|(p, _)| p.eq_ignore_ascii_case(&path))
                {
                    self.dirty |= *current != *priority;
                    *current = *priority;
                } else {
                    self.contexts.push((path, *priority));
                    self.dirty = true;
                }
                Ok(Value::Void)
            }
            (Value::Subsystem(_), "RemoveMappingContext", [context, Value::Struct(kind, _)])
                if kind == "ModifyContextOptions" =>
            {
                if let Some(path) = self
                    .context_path(context)
                    .map_err(|e| format!("Remove mapping: {e}"))?
                {
                    let before = self.contexts.len();
                    self.contexts
                        .retain(|(p, _)| !p.eq_ignore_ascii_case(&path));
                    self.dirty |= before != self.contexts.len();
                }
                Ok(Value::Void)
            }
            (Value::Subsystem(_), "ClearAllMappings", []) => {
                self.dirty |= !self.contexts.is_empty();
                self.contexts.clear();
                Ok(Value::Void)
            }
            (Value::Subsystem(_), "HasMappingContext", [context]) => {
                let path = self
                    .context_path(context)
                    .map_err(|e| format!("Check mapping: {e}"))?;
                Ok(Value::Bool(path.is_some_and(|p| {
                    self.contexts
                        .iter()
                        .any(|(s, _)| s.eq_ignore_ascii_case(&p))
                })))
            }
            (Value::SelfObject, _, _) => self
                .invoke(name, args)
                .map_err(|e| format!("Controller {name}: {e}")),
            _ => self
                .player
                .invoke_on(target, name, args)
                .map_err(|e| format!("Controlled object: {e}")),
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

            ("SpawnSystemAtLocation", [_, system, ..]) => {
                let path = self
                    .context_path(system)
                    .map_err(|e| format!("Niagara reference: {e}"))?;
                self.player
                    .spawn_system(path, args)
                    .map_err(|e| format!("Spawn system: {e}"))
            }
            _ => self
                .player
                .invoke(name, args)
                .map_err(|e| format!("Controller native: {e}")),
        }
    }
}
