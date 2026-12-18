use super::FScriptActor;
use crate::local_light::ULocalLightComponent;
use core_uobject::frame::{FScriptClass, ScriptObject, Value};
use std::collections::BTreeMap;

type PreparedMaterialDraw = (
    String,
    BTreeMap<String, crate::materials::FMaterialParameterValue>,
    BTreeMap<String, i32>,
);

pub(super) struct FActorReceiver<'a, 'b> {
    pub id: i32,
    pub profiles: Option<&'a crate::collision_profile::UCollisionProfile>,
    pub actor_classes: &'a [(i32, String)],
    pub world: Option<&'a crate::UWorld>,
    pub sequences: &'a mut BTreeMap<i32, super::sequence::FLevelSequencePlayer>,
    pub delta_seconds: f32,
    pub random: &'a mut u32,
    pub overlaps: &'a super::overlaps::FComponentOverlaps,
    pub next_component: &'a mut i32,
    pub input: &'a mut super::actor_input::FActorInputStack,
    pub view_mode: &'a mut Option<crate::EViewModeIndex>,
    pub sources: &'a BTreeMap<i32, Vec<core_uobject::frame::FGeneratedClassData>>,
    pub particles: &'a mut super::particles::FParticleSystemSpawns,
    pub actors: &'a mut BTreeMap<i32, FScriptActor>,
    pub classes: &'a BTreeMap<i32, Vec<FScriptClass<'b>>>,
    pub lights: &'a BTreeMap<i32, usize>,
    pub components: &'a mut [ULocalLightComponent],
    pub script_materials: &'a mut crate::mesh::script_material::FScriptMaterials,
    pub materials: &'a BTreeMap<i32, String>,
    pub parameters: &'a mut BTreeMap<i32, BTreeMap<String, Value>>,
    pub render_targets:
        &'a mut BTreeMap<i32, crate::texture_render_target_2d::UTextureRenderTarget2D>,
    pub rt_assets: &'a mut BTreeMap<String, i32>,
    pub canvases: &'a mut BTreeMap<i32, (i32, crate::canvas_render_target_2d::UCanvas)>,
    pub runtime_materials: &'a mut BTreeMap<i32, String>,
    pub runtime_programs: &'a mut BTreeMap<String, crate::material_compiler::FMaterialProgram>,
    pub mesh_overrides: &'a mut BTreeMap<(i32, i32), String>,
    pub streaming_levels: &'a mut Vec<crate::level_streaming::ULevelStreaming>,
    pub data_layer_manager: &'a mut Option<crate::data_layer_manager::UDataLayerManager>,
    pub input_content: &'a std::path::Path,
    pub stack: Vec<(i32, usize)>,
}

impl FActorReceiver<'_, '_> {
    /// Resolve mounted input assets without retaining package-local import numbers.
    fn input_asset(&self, reference: &Value) -> Result<String, String> {
        match reference {
            Value::ExternalObject(path, _) => Ok(path.clone()),
            Value::Object(index) => self
                .active_package()
                .ok_or("Missing input source")?
                .imported_package(*index)
                .map_err(|e| format!("Input asset {index}: {e}"))?
                .map(str::to_owned)
                .ok_or_else(|| format!("Missing input import {index}")),
            _ => Err(format!("Invalid input reference {reference:?}")),
        }
    }

    /// Queue local subsystem changes for the next input evaluation.
    fn enhanced_input(&mut self, name: &str, args: &[Value]) -> Result<Value, String> {
        match (name, args) {
            ("AddMappingContext", [reference, Value::Int(priority), Value::Struct(kind, _)])
                if kind == "ModifyContextOptions" =>
            {
                let path = self
                    .input_asset(reference)
                    .map_err(|e| format!("Add context: {e}"))?;
                if let Some((_, current)) = self
                    .input
                    .contexts
                    .iter_mut()
                    .find(|(key, _)| key.eq_ignore_ascii_case(&path))
                {
                    *current = *priority
                } else {
                    self.input.contexts.push((path, *priority))
                }
            }
            ("RemoveMappingContext", [reference, Value::Struct(kind, _)])
                if kind == "ModifyContextOptions" =>
            {
                let path = self
                    .input_asset(reference)
                    .map_err(|e| format!("Remove context: {e}"))?;
                self.input
                    .contexts
                    .retain(|(key, _)| !key.eq_ignore_ascii_case(&path));
            }
            ("ClearAllMappings", []) => self.input.contexts.clear(),
            ("HasMappingContext", [reference]) => {
                let path = self
                    .input_asset(reference)
                    .map_err(|e| format!("Lookup context: {e}"))?;
                return Ok(Value::Bool(
                    self.input
                        .contexts
                        .iter()
                        .any(|(key, _)| key.eq_ignore_ascii_case(&path)),
                ));
            }
            (
                "InjectInputForAction",
                [
                    reference,
                    Value::InputAction(value),
                    Value::Array(modifiers),
                    Value::Array(triggers),
                ],
            ) if modifiers.values().is_empty() && triggers.values().is_empty() => {
                let path = self
                    .input_asset(reference)
                    .map_err(|e| format!("Injection target: {e}"))?;
                self.input.injections.push((path, *value));
            }
            _ => return Err(format!("Unsupported subsystem call {name} {args:?}")),
        }
        Ok(Value::Void)
    }

    /// Locate the package responsible for native argument layouts and component templates.
    pub(super) fn active_package(&self) -> Option<&core_uobject::package::FPackage> {
        let &(id, index) = self.stack.last()?;
        Some(
            &self
                .sources
                .get(&self.actors.get(&id)?.data.class)?
                .get(index)?
                .package,
        )
    }

    /// Instantiate a spline from the generated class's component template at BeginPlay.
    fn add_component(&mut self, args: &[Value]) -> Result<Value, String> {
        let [
            Value::Name(name),
            Value::Bool(manual),
            Value::Transform(local),
            Value::SelfObject,
            Value::Bool(false),
        ] = args
        else {
            return Err(format!("Unsupported AddComponent {args:?}"));
        };
        let package = self
            .active_package()
            .ok_or("Missing active generated class")?;
        let template = package
            .exports
            .iter()
            .find(|e| &e.name == name)
            .ok_or_else(|| format!("Missing component {name}"))?;
        let class = package
            .object(template.class)
            .map_err(|e| format!("Template type: {e}"))?;
        if class != "SplineComponent" {
            return Err(format!("Unsupported template {class}"));
        }
        let actor = self
            .actors
            .get_mut(&self.id)
            .ok_or("Missing spline owner")?;
        let pose = if *manual {
            **local
        } else {
            actor.data.scene.parent.child(**local, [false; 3])
        };
        let id = *self.next_component;
        *self.next_component = id
            .checked_sub(1)
            .filter(|next| *next > 0)
            .ok_or("Component handles exhausted")?;
        actor
            .data
            .scene
            .splines
            .create(id, pose)
            .map_err(|e| format!("Register {name}: {e}"))?;
        Ok(Value::Object(id))
    }

    /// Transfer controller ownership and remove pending axes from the previous pawn.
    fn possess(&mut self, target: &Value) -> Result<Value, String> {
        let next = match target {
            Value::Object(id)
                if self
                    .actors
                    .get(id)
                    .is_some_and(|a| a.data.character.is_some()) =>
            {
                Some(*id)
            }
            Value::ExternalObject(_, key) if key == "DefaultPawn" => None,
            _ => return Err(format!("Unbound possession target {target:?}")),
        };
        if self.input.controlled == next {
            return Ok(Value::Void);
        }
        if let Some(id) = self.input.controlled {
            let actor = self.actors.get_mut(&id).ok_or("Possessed actor expired")?;
            let body = actor
                .data
                .character
                .as_mut()
                .ok_or("Missing possessed character")?;
            self.input.set_enabled(id, actor.data.input.priority, false);
            body.release();
        }
        if let Some(id) = next {
            let actor = self.actors.get_mut(&id).ok_or("No possession target")?;
            let body = actor.data.character.as_mut().ok_or("Missing character")?;
            body.character.pawn.local_player = true;
            body.activate();
            self.input.set_enabled(id, actor.data.input.priority, true);
        }
        self.input.controlled = next;
        Ok(Value::Void)
    }

    /// Switch the receiver for a cross-package call and restore it on both exits.
    pub(super) fn dispatch(
        &mut self,
        id: i32,
        name: &str,
        args: &mut [Value],
    ) -> Result<Value, String> {
        let layer = self
            .layer(id, name)
            .ok_or_else(|| format!("No generated method {id}.{name}"))?;
        self.dispatch_layer(id, layer, name, args)
            .map_err(|e| format!("Class layer {layer}: {e}"))
    }

    /// Enter a specific class implementation while retaining each layer's persistent locals.
    fn dispatch_layer(
        &mut self,
        id: i32,
        layer: usize,
        name: &str,
        args: &mut [Value],
    ) -> Result<Value, String> {
        if self.stack.len() >= 48 || self.stack.contains(&(id, layer)) {
            return Err(format!("Reentrant class event {id}.{name}"));
        }
        let actor = self.actors.get_mut(&id).ok_or("Missing actor")?;
        if actor.destroyed {
            return Err(format!("Removed actor {id}"));
        }
        let class = &self.classes[&actor.data.class][layer];
        let mut persistent = std::mem::take(&mut actor.frames[layer]);
        let previous = std::mem::replace(&mut self.id, id);
        self.stack.push((id, layer));
        let result = class.process_event_mut(name, args, self, &mut persistent);
        self.stack.pop();
        self.id = previous;
        self.actors
            .get_mut(&id)
            .ok_or("Expired event owner")?
            .frames[layer] = persistent;
        let result = result.map_err(|e| format!("Actor {id}.{name}: {e}"))?;
        if !self.stack.iter().any(|&(owner, _)| owner == id) && !self.actors[&id].flushing {
            self.flush_callbacks(id)
                .map_err(|e| format!("Callbacks on {id}: {e}"))?
        }
        Ok(result)
    }

    /// Drain seek events once the active ubergraph has returned its persistent locals.
    fn flush_callbacks(&mut self, id: i32) -> Result<(), String> {
        if self.actors[&id].callbacks.is_empty() {
            return Ok(());
        }
        self.actors
            .get_mut(&id)
            .ok_or("Missing callback owner")?
            .flushing = true;
        let result = self.drain_callbacks(id);
        let actor = self.actors.get_mut(&id).ok_or("Missing timeline owner")?;
        actor.flushing = false;
        actor.callbacks.clear();
        result.map_err(|e| format!("Timeline events: {e}"))
    }

    /// Bound cascaded seeks so a graph cannot recurse through its own update indefinitely.
    fn drain_callbacks(&mut self, id: i32) -> Result<(), String> {
        let mut budget = 4096usize;
        loop {
            let actor = self.actors.get_mut(&id).ok_or("Missing event owner")?;
            if actor.callbacks.is_empty() || actor.destroyed {
                return Ok(());
            }
            let pending = std::mem::take(&mut actor.callbacks);
            budget = budget
                .checked_sub(pending.len())
                .ok_or("Timeline callback budget exceeded")?;
            for (binding, mut args) in pending {
                self.dispatch(binding.target, &binding.method, &mut args)
                    .map_err(|e| format!("Seek {}: {e}", binding.method))?;
            }
        }
    }

    /// Search most-derived first, leaving final calls local to their original package.
    fn layer(&self, id: i32, name: &str) -> Option<usize> {
        let actor = self.actors.get(&id)?;
        self.classes
            .get(&actor.data.class)?
            .iter()
            .rposition(|class| class.implements(name))
    }

    /// Route the historical and current PrintString pin layouts to the game viewport and log.
    fn print_string(&mut self, args: &[Value]) -> Result<Value, String> {
        let [
            _,
            Value::String(text),
            Value::Bool(screen),
            Value::Bool(log),
            color,
            extra @ ..,
        ] = args
        else {
            return Err(format!("PrintString pins {args:?}"));
        };
        let (duration, key) = match extra {
            [] => (2., None),
            [Value::Float(d)] => (*d, None),
            [Value::Float(d), Value::Name(key)] => (*d, (key != "None").then(|| key.clone())),
            _ => return Err(format!("PrintString options {extra:?}")),
        };
        if *log {
            tracing::info!(actor = self.id, "{text}")
        }
        if *screen {
            let color = Self::color(color).map_err(|e| format!("PrintString color: {e}"))?;
            if !duration.is_finite() {
                return Err("Invalid display duration".into());
            }
            if key.is_some() {
                self.input.messages.retain(|m| m.key != key)
            }
            self.input
                .messages
                .push(super::actor_input::FScreenMessage {
                    text: text.clone(),
                    color,
                    key,
                    remaining: if duration < 0. { 2. } else { duration },
                });
        }
        Ok(Value::Void)
    }

    /// Deliver signed generic damage to a linked actor or queue it for the local pawn VM.
    fn apply_damage(
        &mut self,
        target: &Value,
        amount: f32,
        instigator: &Value,
        causer: &Value,
        kind: &Value,
    ) -> Result<Value, String> {
        if !amount.is_finite() {
            return Err("Nonfinite damage".into());
        }
        if amount == 0. || matches!(target, Value::Object(0)) {
            return Ok(Value::Float(0.));
        }
        let damage_type = match kind {
            Value::Object(0) => {
                Value::ExternalObject("DamageType".into(), "Default__DamageType".into())
            }
            Value::Object(index) if *index < 0 => {
                let class = self
                    .active_package()
                    .ok_or("No damage context")?
                    .object(*index)
                    .map_err(|e| format!("Damage type: {e}"))?;
                Value::ExternalObject(class.to_owned(), format!("Default__{class}"))
            }
            Value::ExternalObject(..) => kind.clone(),
            _ => return Err(format!("Invalid damage type {kind:?}")),
        };
        let mut event = [
            Value::Float(amount),
            damage_type,
            instigator.clone(),
            causer.clone(),
        ];
        match target {
            Value::ExternalObject(_, key) if key == "DefaultPawn" => self.input.damage.push(event),
            Value::Object(id) if self.actors.get(id).is_some_and(|a| !a.destroyed) => {
                if self.layer(*id, "ReceiveAnyDamage").is_some() {
                    self.dispatch(*id, "ReceiveAnyDamage", &mut event)
                        .map_err(|e| format!("Damage actor {id}: {e}"))?;
                }
                let mut values = vec![Value::Object(*id)];
                values.extend(event);
                let previous = std::mem::replace(&mut self.id, *id);
                let result = self.broadcast("OnTakeAnyDamage", &values);
                self.id = previous;
                result.map_err(|e| format!("Damage listeners: {e}"))?;
            }
            _ => return Err(format!("Unresolved damage recipient {target:?}")),
        }
        Ok(Value::Float(amount))
    }

    /// Tear down gameplay callbacks without moving the active Blueprint stack frame.
    fn destroy_actor(&mut self) -> Result<Value, String> {
        let actor = self
            .actors
            .get_mut(&self.id)
            .ok_or("Missing destruction target")?;
        actor.destroyed = true;
        actor.latent.remove_actions_for_object();
        actor.callbacks.clear();
        actor.data.tick.enabled = false;
        self.input
            .set_enabled(self.id, actor.data.input.priority, false);
        if self.input.controlled == Some(self.id) {
            self.input.controlled = None
        }
        Ok(Value::Void)
    }

    /// Require a complete finite FLinearColor before writing a native field.
    fn color(value: &Value) -> Result<[f32; 4], String> {
        if let Value::Struct(kind, channels) = value
            && kind == "LinearColor"
            && let [
                Value::Float(r),
                Value::Float(g),
                Value::Float(b),
                Value::Float(a),
            ] = channels.as_slice()
            && [r, g, b, a].iter().all(|v| v.is_finite())
        {
            return Ok([*r, *g, *b, *a]);
        }
        Err(format!("Expected LinearColor, got {value:?}"))
    }

    /// Route light changes directly to the local component consumed by scene extraction.
    fn light(
        light: &mut ULocalLightComponent,
        name: &str,
        args: &[Value],
    ) -> Result<Value, String> {
        match (name, args) {
            ("SetIntensity", [Value::Float(value)]) if value.is_finite() => {
                light.intensity = *value
            }
            ("SetLightColor", [value] | [value, Value::Bool(_)]) => {
                let [r, g, b, _] = Self::color(value).map_err(|e| format!("Light color: {e}"))?;
                light.color = [r, g, b];
            }
            ("SetAttenuationRadius", [Value::Float(radius)])
                if radius.is_finite() && *radius >= 0. =>
            {
                light.attenuation_radius = *radius
            }
            (
                "SetVisibility",
                [Value::Bool(visible)] | [Value::Bool(visible), Value::Bool(false)],
            ) => light.visible = *visible,
            ("IsVisible", []) => return Ok(Value::Bool(light.visible)),
            ("GetLightColor", []) => {
                let [r, g, b] = light.color;
                return Ok(Value::Struct(
                    "LinearColor".into(),
                    vec![
                        Value::Float(r),
                        Value::Float(g),
                        Value::Float(b),
                        Value::Float(1.),
                    ],
                ));
            }
            _ => return Err(format!("Unsupported light method {name} {args:?}")),
        }
        Ok(Value::Void)
    }

    /// Keep material overrides private to the target MID, even with a shared parent.
    fn material(&mut self, id: i32, name: &str, args: &[Value]) -> Result<Value, String> {
        let [Value::Name(parameter), value] = args else {
            return Err(format!("Invalid {name} arguments"));
        };
        let stored = match (name, value) {
            ("SetVectorParameterValue", _) => {
                Self::color(value).map_err(|e| format!("Vector {parameter}: {e}"))?;
                value.clone()
            }
            ("SetScalarParameterValue", Value::Float(x)) if x.is_finite() => value.clone(),
            ("SetScalarParameterValue", Value::Double(x)) if x.is_finite() => {
                Value::Float(*x as f32)
            }
            ("SetTextureParameterValue", Value::Object(idx)) if *idx < 0 => {
                let path = self.resolve_pkg_path(value)?;
                Value::ExternalObject(path, String::new())
            }
            ("SetTextureParameterValue", Value::Object(_) | Value::ExternalObject(..)) => {
                value.clone()
            }
            _ => return Err(format!("Unsupported material call {name} {parameter}")),
        };
        let fields = self.parameters.entry(id).or_default();
        let key = fields
            .keys()
            .find(|key| key.eq_ignore_ascii_case(parameter))
            .cloned()
            .unwrap_or_else(|| parameter.clone());
        fields.insert(key, stored);
        Ok(Value::Void)
    }
}

impl ScriptObject for FActorReceiver<'_, '_> {
    const OUTPUTS: &'static [(&'static str, &'static [usize])] = &[
        ("GetComponentBounds", &[1, 2, 3]),
        ("GetLocalBounds", &[0, 1]),
        ("GetActorBounds", &[1, 2]),
        ("LineTraceSingle", &[7]),
        ("BeginDrawCanvasToRenderTarget", &[2, 3, 4]),
        ("BoxTraceSingleForObjects", &[9]),
        ("K2_AddActorWorldOffset", &[2]),
        ("K2_SetActorLocation", &[2]),
        ("GetHitResultUnderCursorByChannel", &[2]),
        ("K2_SetActorTransform", &[2]),
        ("K2_AddActorLocalRotation", &[2]),
        ("BreakRotator", &[1, 2, 3]),
        ("BreakRot", &[1, 2, 3]),
        ("GetOverlappingActors", &[0]),
        ("GetAllActorsOfClass", &[2]),
        ("Array_Get", &[2]),
        ("SliceProceduralMesh", &[4]),
        ("BreakColor", &[1, 2, 3, 4]),
        ("BreakVector", &[1, 2, 3]),
        ("BreakVector2D", &[1, 2]),
        ("GetInputMouseDelta", &[0, 1]),
        ("K2_SetRelativeLocation", &[2]),
        ("K2_SetWorldLocation", &[2]),
        ("K2_SetRelativeRotation", &[2]),
        ("K2_SetWorldRotation", &[2]),
        ("K2_SetRelativeTransform", &[2]),
        ("K2_SetWorldTransform", &[2]),
        ("K2_AddRelativeLocation", &[2]),
        ("K2_AddWorldOffset", &[2]),
        ("K2_AddLocalOffset", &[2]),
        ("K2_AddLocalRotation", &[2]),
        ("K2_AddRelativeRotation", &[2]),
        ("K2_AddWorldRotation", &[2]),
        (
            "BreakHitResult",
            crate::pawn::controller::FHitResult::OUTPUTS,
        ),
    ];

    /// Forward mutable array parameters through Kismet's custom thunks.
    fn reference_slots(&self, name: &str) -> &'static [usize] {
        crate::kismet_math::UKismetMathLibrary::references(name)
    }

    /// Resolve Blueprint interface casts against the placed actor's inherited declarations.
    fn is_a(&self, target: &Value, class: &str) -> Result<bool, String> {
        match target {
            Value::Object(id) => Ok(self.actors.get(id).is_some_and(|actor| {
                actor
                    .data
                    .interfaces
                    .iter()
                    .any(|n| n.eq_ignore_ascii_case(class))
                    || self.sources.get(&actor.data.class).is_some_and(|layers| {
                        layers
                            .iter()
                            .any(|layer| layer.package.object(layer.owner) == Ok(class))
                    })
            })),
            Value::ExternalObject(kind, key) => Ok(kind.eq_ignore_ascii_case(class)
                || (key == "DefaultPawn" && matches!(class, "Character" | "Pawn" | "Actor"))),
            _ => Ok(false),
        }
    }

    /// Route final superclass calls to the declared implementation, bypassing virtual lookup.
    fn invoke_import(
        &mut self,
        owner: &str,
        name: &str,
        args: &mut [Value],
    ) -> Result<Value, String> {
        if let Some(&(id, active)) = self.stack.last()
            && id == self.id
            && let Some(actor) = self.actors.get(&id)
            && let Some(layers) = self.sources.get(&actor.data.class)
            && let Some(index) = layers
                .iter()
                .take(active)
                .position(|layer| layer.package.object(layer.owner) == Ok(owner))
        {
            let layer = (0..=index)
                .rev()
                .find(|&i| self.classes[&actor.data.class][i].implements(name))
                .ok_or_else(|| format!("Missing parent {owner}.{name}"))?;
            return self
                .dispatch_layer(id, layer, name, args)
                .map_err(|e| format!("Super {owner}.{name}: {e}"));
        }
        self.invoke(name, args)
            .map_err(|e| format!("Native {owner}.{name}: {e}"))
    }

    /// Select the receiving object's override instead of the caller's definition.
    fn redirects_virtual(&self, name: &str) -> bool {
        self.layer(self.id, name)
            .is_some_and(|layer| self.stack.last() != Some(&(self.id, layer)))
    }

    /// Maintain unique object and method pairs on the actual delegate owner.
    fn mutate_delegate(
        &mut self,
        owner: &Value,
        field: &str,
        operation: core_uobject::frame::EDelegateOperation,
        callback: Option<&Value>,
    ) -> Result<(), String> {
        use core_uobject::frame::EDelegateOperation;
        let resolve = |v: &Value| match v {
            Value::SelfObject => Ok(self.id),
            Value::Object(id) if self.actors.contains_key(id) => Ok(*id),
            _ => Err(format!("Invalid script delegate object {v:?}")),
        };
        let id = resolve(owner).map_err(|e| format!("Publisher: {e}"))?;
        if operation == EDelegateOperation::Clear {
            self.actors
                .get_mut(&id)
                .ok_or("Missing publisher")?
                .data
                .delegates
                .remove(field);
            return Ok(());
        }
        let Some(Value::Struct(kind, pins)) = callback else {
            return Err("Missing script delegate".into());
        };
        let [target, Value::Name(method)] = pins.as_slice() else {
            return Err(format!("Malformed {kind}"));
        };
        let target = resolve(target).map_err(|e| format!("Listener: {e}"))?;
        if kind != "ScriptDelegate" || self.layer(target, method).is_none() {
            return Err(format!("Unbound delegate {target}.{method}"));
        }
        let list = self
            .actors
            .get_mut(&id)
            .ok_or("Lost publisher")?
            .data
            .delegates
            .entry(field.into())
            .or_default();
        let matches = |entry: &crate::timeline::FScriptDelegate| {
            entry.target == target && entry.method.eq_ignore_ascii_case(method)
        };
        if operation == EDelegateOperation::Remove {
            list.retain(|entry| !matches(entry))
        } else if !list.iter().any(matches) {
            list.push(crate::timeline::FScriptDelegate {
                target,
                method: method.clone(),
            })
        }
        Ok(())
    }

    /// Snapshot the invocation list so callbacks can safely update actor state.
    fn broadcast(&mut self, field: &str, args: &[Value]) -> Result<(), String> {
        let actor = self.actors.get(&self.id).ok_or("Missing delegate owner")?;
        if let Some(listeners) = actor.data.delegates.get(field).cloned() {
            for binding in listeners.iter().rev() {
                if self
                    .actors
                    .get(&binding.target)
                    .is_some_and(|a| a.destroyed)
                {
                    continue;
                }
                self.dispatch(binding.target, &binding.method, &mut args.to_vec())
                    .map_err(|e| format!("Listener {}: {e}", binding.method))?;
            }
        }
        Ok(())
    }

    /// Resolve instance overrides against the current placed object.
    fn property(&self, name: &str) -> Result<Value, String> {
        self.actors
            .get(&self.id)
            .and_then(|a| a.data.fields.get(name))
            .cloned()
            .ok_or_else(|| format!("Unbound property {}.{name}", self.id))
    }

    /// Read placed actor properties and current scene component fields across VM contexts.
    fn property_on(&self, target: &Value, name: &str) -> Result<Value, String> {
        match target {
            Value::SelfObject => self
                .property(name)
                .map_err(|e| format!("Actor property {name}: {e}")),
            Value::Object(id) => self
                .actors
                .get(id)
                .and_then(|actor| actor.data.fields.get(name))
                .cloned()
                .or_else(|| self.actors.get(&self.id)?.data.scene.property(*id, name))
                .ok_or_else(|| format!("Unbound context {id}.{name}")),
            Value::ExternalObject(_, key)
                if key == "DefaultPawn" && name == "CharacterMovement" =>
            {
                Ok(Value::ExternalObject(
                    "CharacterMovementComponent".into(),
                    key.clone(),
                ))
            }
            Value::ExternalObject(kind, _) if kind == "PlayerController" => self
                .input
                .pointer
                .get(name)
                .ok_or_else(|| format!("Unknown controller field {name}")),
            _ => Err(format!("Invalid property target {target:?}.{name}")),
        }
    }

    /// Forward native movement property assignments from nested Blueprint contexts.
    fn set_property_on(&mut self, target: &Value, name: &str, value: Value) -> Result<(), String> {
        match (target, name, value) {
            (Value::ExternalObject(kind, _), key, value) if kind == "PlayerController" => self
                .input
                .pointer
                .set(key, value)
                .map_err(|e| format!("Controller assignment: {e}")),
            (Value::SelfObject, field, value) => self
                .set_property(&[field], value)
                .map_err(|e| format!("Actor assignment: {e}")),
            (Value::ExternalObject(kind, key), "MaxWalkSpeed", Value::Float(speed))
                if kind == "CharacterMovementComponent"
                    && key == "DefaultPawn"
                    && speed.is_finite() =>
            {
                self.input.max_walk_speed = Some(speed.into());
                Ok(())
            }
            (Value::Object(id), "Velocity", Value::Vector(velocity))
                if velocity.iter().all(|v| v.is_finite()) =>
            {
                let actor = self
                    .actors
                    .get_mut(&self.id)
                    .ok_or("Missing velocity owner")?;
                if actor.data.fields.get("CharacterMovement") != Some(&Value::Object(*id)) {
                    return Err(format!("Unknown movement component {id}"));
                }
                actor
                    .data
                    .character
                    .as_mut()
                    .ok_or("Missing movement component")?
                    .movement
                    .velocity = velocity;
                Ok(())
            }
            (owner, key, _) => Err(format!("Unsupported assignment {owner:?}.{key}")),
        }
    }

    /// Store a scalar or whole-struct property assignment.
    fn set_property(&mut self, path: &[&str], value: Value) -> Result<(), String> {
        let [name] = path else {
            return Err(format!("Unsupported actor field {path:?}"));
        };
        self.actors
            .get_mut(&self.id)
            .ok_or("Missing current actor")?
            .data
            .fields
            .insert((*name).into(), value);
        Ok(())
    }

    /// Bind native math calls, including reflected output parameters.
    fn invoke(&mut self, name: &str, args: &mut [Value]) -> Result<Value, String> {
        if self.redirects_virtual(name) {
            return self
                .dispatch(self.id, name, args)
                .map_err(|e| format!("Virtual {name}: {e}"));
        }
        if matches!(
            name,
            "Delay" | "RetriggerableDelay" | "DelayUntilNextTick" | "DelayUntilNextFrame"
        ) {
            let actor = self.actors.get_mut(&self.id).ok_or("No delay target")?;
            return actor
                .latent
                .invoke_delay(name, args)
                .map_err(|e| format!("Actor {} delay: {e}", self.id))?
                .ok_or_else(|| format!("Invalid {name} arguments {args:?}"));
        }
        if name == "SliceProceduralMesh" {
            return self
                .slice_mesh(args)
                .map_err(|e| format!("SliceProceduralMesh: {e}"));
        }
        if name == "AddComponent" {
            return self
                .add_component(args)
                .map_err(|e| format!("Construct component: {e}"));
        }
        if name == "BreakVector"
            && self.active_package().is_some_and(|p| p.summary.ue5 < 1004)
            && let [Value::Vector(v), x, y, z] = args
        {
            *x = Value::Float(v[0] as f32);
            *y = Value::Float(v[1] as f32);
            *z = Value::Float(v[2] as f32);
            return Ok(Value::Void);
        }
        if name.starts_with("Array_") {
            return crate::kismet_array::UKismetArrayLibrary::invoke(name, args)
                .map_err(|e| format!("Actor array operation: {e}"));
        }
        if matches!(
            name,
            "GetWorldSubsystem"
                | "CreateDynamicMaterialInstance"
                | "LoadStreamLevel"
                | "UnloadStreamLevel"
        ) {
            return self.invoke_world_or_mid(name, args);
        }
        if matches!(
            name,
            "CreateRenderTarget2D"
                | "ClearRenderTarget2D"
                | "ReleaseRenderTarget2D"
                | "ResizeRenderTarget2D"
                | "DrawMaterialToRenderTarget"
                | "BeginDrawCanvasToRenderTarget"
                | "EndDrawCanvasToRenderTarget"
        ) {
            return self.invoke_render_target(name, args);
        }
        if name == "LineTraceSingle" {
            return self.invoke_line_trace(args);
        }
        if let Some(value) = crate::kismet_math::UKismetMathLibrary::invoke(name, args) {
            if matches!(
                name,
                "VSize" | "VSizeSquared" | "VSizeXY" | "VSizeXYSquared" | "Dot_VectorVector"
            ) && self.active_package().is_some_and(|p| p.summary.ue5 < 1004)
                && let Value::Double(v) = value
            {
                return Ok(Value::Float(v as f32));
            }
            return Ok(value);
        }
        if matches!(name, "SpawnEmitterAtLocation" | "SpawnSystemAttached") {
            let (_, layer) = self.stack.last().ok_or("No executing emitter frame")?;
            let actor = self.actors.get(&self.id).ok_or("No emitter owner")?;
            let data = self
                .sources
                .get(&actor.data.class)
                .and_then(|layers| layers.get(*layer))
                .ok_or("No emitter package")?;
            if name == "SpawnSystemAttached" {
                return self
                    .particles
                    .attach(&data.package, args)
                    .map_err(|e| format!("Actor {} attached system: {e}", self.id));
            }
            return self
                .particles
                .spawn(&data.package, args)
                .map_err(|e| format!("Spawn emitter: {e}"));
        }
        match (name, args) {
            ("ApplyDamage", [target, Value::Float(amount), instigator, causer, kind]) => self
                .apply_damage(target, *amount, instigator, causer, kind)
                .map_err(|e| format!("Apply damage: {e}")),
            ("PrintString", args) => self
                .print_string(args)
                .map_err(|e| format!("Debug message: {e}")),
            ("K2_DestroyActor", []) => self
                .destroy_actor()
                .map_err(|e| format!("Destroy actor: {e}")),
            ("SetActorTickEnabled", [Value::Bool(enabled)]) => {
                self.actors
                    .get_mut(&self.id)
                    .ok_or("No tick owner")?
                    .data
                    .tick
                    .enabled = *enabled;
                Ok(Value::Void)
            }
            ("IsActorTickEnabled", []) => Ok(Value::Bool(
                self.actors
                    .get(&self.id)
                    .ok_or("Missing tick owner")?
                    .data
                    .tick
                    .enabled,
            )),
            ("Conv_DoubleToString", [Value::Double(number)]) => {
                let mut text = format!("{:.6}", if *number == 0. { 0. } else { *number });
                if text.contains('.') {
                    while text.ends_with('0') {
                        text.pop();
                    }
                    if text.ends_with('.') {
                        text.push('0')
                    }
                }
                Ok(Value::String(text))
            }
            ("Conv_IntToString", [Value::Int(value)]) => Ok(Value::String(value.to_string())),
            ("MakeLiteralText" | "Conv_StringToText", [Value::String(text)]) => {
                Ok(Value::String(text.clone()))
            }
            ("GetAllActorsOfClass", [_, Value::Object(class), out]) => {
                let package = self
                    .active_package()
                    .ok_or("Missing gameplay class context")?;
                let kind = package
                    .object(*class)
                    .map_err(|e| format!("Actor query class: {e}"))?;
                let source = package
                    .imported_package(*class)
                    .map_err(|e| format!("Actor query package: {e}"))?;
                let mut ordered = Vec::new();
                for (slot, (id, class)) in self.actor_classes.iter().enumerate() {
                    if class == kind && !self.actors.contains_key(id) {
                        ordered.push((slot, *id))
                    }
                }
                for (&id, actor) in self.actors.iter() {
                    if actor.destroyed {
                        continue;
                    }
                    let layers = self
                        .sources
                        .get(&actor.data.class)
                        .ok_or("Unlinked query actor")?;
                    if layers.iter().any(|layer| {
                        layer.package.object(layer.owner) == Ok(kind)
                            && source.is_none_or(|path| path == layer.package_name)
                    }) {
                        ordered.push((actor.data.scene.slot, id));
                    }
                }
                ordered.sort_unstable();
                let mut array = core_uobject::frame::FScriptArray::empty("ObjectProperty");
                for (i, (_, id)) in ordered.into_iter().enumerate() {
                    array
                        .insert(i, Value::Object(id))
                        .map_err(|e| format!("Actor query result {i}: {e}"))?;
                }
                *out = Value::Array(array);
                Ok(Value::Void)
            }
            ("RandomFloatInRange", [Value::Float(low), Value::Float(high)]) => {
                *self.random = self.random.wrapping_mul(196314165).wrapping_add(907633515);
                let fraction = (*self.random >> 9) as f32 / 8388608.;
                Ok(Value::Float(*low + (*high - *low) * fraction))
            }
            ("GetPlayerPawn" | "GetPlayerCharacter", [_, Value::Int(index)]) => {
                if *index != 0 {
                    return Ok(Value::Object(0));
                }
                Ok(self.input.controlled.map(Value::Object).unwrap_or_else(|| {
                    Value::ExternalObject(
                        self.input
                            .default_class
                            .clone()
                            .unwrap_or_else(|| "Character".into()),
                        "DefaultPawn".into(),
                    )
                }))
            }
            (
                "SetCinematicMode",
                [
                    Value::Bool(enabled),
                    Value::Bool(hide),
                    Value::Bool(hud),
                    Value::Bool(movement),
                    Value::Bool(turn),
                ],
            ) => {
                self.input.cinematic = *enabled;
                self.input.hide_player = *enabled && *hide;
                if *hud {
                    self.input.hide_hud = *enabled
                }
                if *movement {
                    self.input.ignore_move = *enabled
                }
                if *turn {
                    self.input.ignore_look = *enabled
                }
                Ok(Value::Void)
            }
            (
                "K2_SetActorLocation",
                [Value::Vector(location), sweep, hit, Value::Bool(teleport)],
            ) => {
                let mut pose = self
                    .actors
                    .get(&self.id)
                    .ok_or("Missing location owner")?
                    .data
                    .scene
                    .parent;
                pose.translation = *location;
                let mut values = [
                    Value::Transform(Box::new(pose)),
                    sweep.clone(),
                    Value::Void,
                    Value::Bool(*teleport),
                ];
                let result = self
                    .invoke("K2_SetActorTransform", &mut values)
                    .map_err(|e| format!("Set actor location: {e}"))?;
                *hit = std::mem::replace(&mut values[2], Value::Void);
                Ok(result)
            }
            (
                "K2_SetActorTransform",
                [Value::Transform(pose), sweep, hit, Value::Bool(teleport)],
            ) => {
                let actor = self
                    .actors
                    .get_mut(&self.id)
                    .ok_or("Missing transform target")?;
                actor
                    .data
                    .scene
                    .set_transform(**pose, sweep, hit)
                    .map_err(|e| format!("Set actor transform: {e}"))?;
                if let Some(body) = &mut actor.data.character {
                    body.movement.position = pose.translation;
                    if !*teleport {
                        body.movement.velocity = [0.; 3]
                    }
                }
                Ok(Value::Bool(true))
            }
            (
                "GetLocalPlayerSubSystemFromPlayerController",
                [Value::ExternalObject(controller, _), Value::Object(class)],
            ) if controller == "PlayerController"
                && self.active_package().is_some_and(|p| {
                    p.object(*class) == Ok("EnhancedInputLocalPlayerSubsystem")
                }) =>
            {
                Ok(Value::Subsystem(*class))
            }
            (
                "MakeInputActionValueOfType",
                [
                    Value::Double(x),
                    Value::Double(y),
                    Value::Double(z),
                    Value::Int(kind),
                ],
            ) if (0..=3).contains(kind) => {
                let mut value = [*x, *y, *z];
                value[(*kind as usize).max(1)..].fill(0.);
                Ok(Value::InputAction(value))
            }
            ("Conv_InputActionValueToBool", [Value::InputAction(v)]) => {
                Ok(Value::Bool(v.iter().any(|x| *x != 0.)))
            }
            ("Conv_InputActionValueToAxis1D", [Value::InputAction(v)]) => Ok(Value::Double(v[0])),
            ("Conv_InputActionValueToAxis2D", [Value::InputAction(v)]) => {
                Ok(Value::Vector2([v[0], v[1]]))
            }
            ("Conv_InputActionValueToAxis3D", [Value::InputAction(v)]) => Ok(Value::Vector(*v)),
            ("K2_AddActorWorldOffset", [Value::Vector(delta), sweep, hit, teleport]) => {
                let start = self
                    .actors
                    .get(&self.id)
                    .ok_or("Missing offset actor")?
                    .data
                    .scene
                    .parent
                    .translation;
                let mut pins = [
                    Value::Vector(std::array::from_fn(|i| start[i] + delta[i])),
                    sweep.clone(),
                    Value::Void,
                    teleport.clone(),
                ];
                self.invoke("K2_SetActorLocation", &mut pins)
                    .map_err(|e| format!("World offset: {e}"))?;
                *hit = std::mem::replace(&mut pins[2], Value::Void);
                Ok(Value::Void)
            }
            ("K2_SetActorRotation", [Value::Rotator(rot), Value::Bool(teleport)]) => {
                let mut pose = self
                    .actors
                    .get(&self.id)
                    .ok_or("Missing rotation actor")?
                    .data
                    .scene
                    .parent;
                pose.rotation = ue_core::transform::FQuat::from_rotator(*rot);
                self.invoke(
                    "K2_SetActorTransform",
                    &mut [
                        Value::Transform(Box::new(pose)),
                        Value::Bool(false),
                        Value::Void,
                        Value::Bool(*teleport),
                    ],
                )
                .map_err(|e| format!("Rotate actor: {e}"))
            }
            (
                "BoxTraceSingleForObjects",
                [
                    _,
                    Value::Vector(start),
                    Value::Vector(end),
                    Value::Vector(half),
                    Value::Rotator(rotation),
                    Value::Array(types),
                    Value::Bool(complex),
                    Value::Array(ignore),
                    _,
                    out,
                    Value::Bool(skip),
                    ..,
                ],
            ) => {
                let profiles = self.profiles.ok_or("No collision profiles")?;
                let objects = types
                    .values()
                    .iter()
                    .map(|value| {
                        let Value::Int(index) = value else {
                            return Err(format!("Invalid object type {value:?}"));
                        };
                        profiles
                            .object_channel(*index)
                            .ok_or_else(|| format!("Unknown query type {index}"))
                    })
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|e| format!("Object filter: {e}"))?;
                let mut query = crate::scene_query::FBoxQuery {
                    start: *start,
                    end: *end,
                    half: *half,
                    rotation: ue_core::transform::FQuat::from_rotator(*rotation),
                    objects,
                    complex: *complex,
                    direction: [0.; 3],
                };
                let contact = query
                    .sweep(self.world.ok_or("No active trace world")?, |id| {
                        (!*skip || id != self.id) && !ignore.values().contains(&Value::Object(id))
                    })
                    .map_err(|e| format!("Box sweep: {e}"))?;
                *out = match contact {
                    Some(h) => h.result.placed(h.actor, h.component, false),
                    None => Value::Struct(
                        "HitResult".into(),
                        crate::pawn::controller::FHitResult::pins(None),
                    ),
                };
                Ok(Value::Bool(contact.is_some()))
            }
            ("GetComponentBounds", [Value::Object(id), center, extent, radius]) => {
                let owner = self.actors.get(&self.id).ok_or("Missing bounds actor")?;
                let shape = self
                    .world
                    .and_then(|w| w.geometry.as_ref())
                    .and_then(|s| s.components.get(owner.data.scene.slot))
                    .and_then(|s| s.as_ref())
                    .ok_or("Missing component geometry")?;
                let faces = shape
                    .component_faces(*id)
                    .filter(|v| !v.is_empty())
                    .ok_or_else(|| format!("Missing bounds for {id}"))?;
                let mut low = [f64::INFINITY; 3];
                let mut high = [f64::NEG_INFINITY; 3];
                for p in faces.iter().flatten() {
                    for i in 0..3 {
                        low[i] = low[i].min(p[i].into());
                        high[i] = high[i].max(p[i].into())
                    }
                }
                let half: [f64; 3] = std::array::from_fn(|i| (high[i] - low[i]) * 0.5);
                *center = Value::Vector(std::array::from_fn(|i| low[i] + half[i]));
                *extent = Value::Vector(half);
                *radius = Value::Float(half[0].hypot(half[1]).hypot(half[2]) as f32);
                Ok(Value::Void)
            }
            ("GetPlayerController", [_, Value::Int(index)]) => Ok(if *index == 0 {
                Value::ExternalObject("PlayerController".into(), index.to_string())
            } else {
                Value::Object(0)
            }),
            ("EnableInput" | "DisableInput", [Value::ExternalObject(kind, _)])
                if kind == "PlayerController" =>
            {
                let actor = self.actors.get(&self.id).ok_or("No input owner")?;
                self.input
                    .set_enabled(self.id, actor.data.input.priority, name == "EnableInput");
                Ok(Value::Void)
            }
            ("GetWorldDeltaSeconds", [_]) => Ok(
                if self.active_package().is_some_and(|p| p.summary.ue5 >= 1004) {
                    Value::Double(self.delta_seconds.into())
                } else {
                    Value::Float(self.delta_seconds)
                },
            ),
            ("SetActorRelativeScale3D" | "SetActorScale3D", [Value::Vector(scale)])
                if scale.iter().all(|x| x.is_finite()) =>
            {
                self.actors
                    .get_mut(&self.id)
                    .ok_or("No scale target")?
                    .data
                    .scene
                    .parent
                    .scale = *scale;
                Ok(Value::Void)
            }
            ("IsValid", [value]) => Ok(Value::Bool(match value {
                Value::Object(index) if *index < 0 => self
                    .active_package()
                    .is_some_and(|pkg| pkg.object(*index).is_ok()),
                Value::Object(index) => {
                    *index > 0
                        && !self.actors.values().any(|a| a.removed.contains(index))
                        && (self.actors.get(index).is_some_and(|a| !a.destroyed)
                            || self.lights.contains_key(index)
                            || self.materials.contains_key(index)
                            || self.actors.values().any(|actor| {
                                actor.data.scene.world(*index).is_some()
                                    || actor.data.timelines.contains_key(index)
                            }))
                }
                Value::ExternalObject(kind, key) if kind == "ParticleSystemComponent" => {
                    let serial = key
                        .parse::<u64>()
                        .map_err(|e| format!("Particle handle {key}: {e}"))?;
                    self.particles.emitting(serial).is_some()
                }
                Value::SelfObject | Value::ExternalObject(..) => true,
                _ => false,
            })),
            ("GetVelocity", []) => {
                let actor = self.actors.get(&self.id).ok_or("Missing velocity target")?;
                Ok(Value::Vector(
                    actor
                        .data
                        .character
                        .as_ref()
                        .map_or([0.; 3], |body| body.movement.velocity),
                ))
            }
            (
                "Jump"
                | "StopJumping"
                | "AddMovementInput"
                | "CanJump"
                | "GetPendingMovementInputVector"
                | "GetLastMovementInputVector",
                pins,
            ) => {
                let body = self
                    .actors
                    .get_mut(&self.id)
                    .and_then(|actor| actor.data.character.as_mut())
                    .ok_or_else(|| format!("No character for {name}"))?;
                body.character.pawn.ignore_move_input = self.input.ignore_move;
                body.character.pawn.ignore_look_input = self.input.ignore_look;
                let value = body
                    .character
                    .invoke(name, pins)
                    .map_err(|e| format!("Character {name}: {e}"))?;
                if matches!(name, "Jump" | "AddMovementInput") {
                    body.activate()
                }
                Ok(value)
            }
            ("K2_AddActorLocalRotation", [Value::Rotator(delta), sweep, hit, Value::Bool(_)]) => {
                let scene = &mut self
                    .actors
                    .get_mut(&self.id)
                    .ok_or("Missing rotation target")?
                    .data
                    .scene;
                scene
                    .rotate(*delta, sweep, hit)
                    .map_err(|e| format!("Actor local rotation: {e}"))?;
                Ok(Value::Void)
            }
            ("K2_GetActorLocation", []) => Ok(Value::Vector(
                self.actors
                    .get(&self.id)
                    .ok_or("Missing location owner")?
                    .data
                    .scene
                    .parent
                    .translation,
            )),
            ("GetTransform" | "GetActorTransform", []) => Ok(Value::Transform(Box::new(
                self.actors
                    .get(&self.id)
                    .ok_or("Missing transform owner")?
                    .data
                    .scene
                    .parent,
            ))),
            ("K2_GetActorRotation", []) => Ok(Value::Rotator(
                self.actors
                    .get(&self.id)
                    .ok_or("Missing rotation owner")?
                    .data
                    .scene
                    .rotation(),
            )),
            ("EqualEqual_ByteByte", [Value::Int(x), Value::Int(y)]) => Ok(Value::Bool(x == y)),
            ("MakeRot", [Value::Float(pitch), Value::Float(yaw), Value::Float(roll)]) => {
                Ok(Value::Rotator([*pitch, *yaw, *roll].map(f64::from)))
            }
            ("SelectString", [Value::String(a), Value::String(b), Value::Bool(flag)]) => {
                Ok(Value::String(if *flag { a.clone() } else { b.clone() }))
            }
            ("LinearColorLerp", [a, b, Value::Float(t)]) => {
                let start = Self::color(a).map_err(|e| format!("Start color: {e}"))?;
                let end = Self::color(b).map_err(|e| format!("End color: {e}"))?;
                Ok(Value::Struct(
                    "LinearColor".into(),
                    start
                        .into_iter()
                        .zip(end)
                        .map(|(x, y)| Value::Float(x + (y - x) * *t))
                        .collect(),
                ))
            }
            ("ExecuteConsoleCommand", [_, Value::String(command), _]) => {
                let mut words = command.split_whitespace();
                match (words.next(), words.next(), words.next()) {
                    (Some(cmd), Some(mode), None) if cmd.eq_ignore_ascii_case("viewmode") => {
                        *self.view_mode = Some(match mode.to_ascii_lowercase().as_str() {
                            "lit" => crate::EViewModeIndex::Lit,
                            "unlit" => crate::EViewModeIndex::Unlit,
                            "lightingonly" => crate::EViewModeIndex::LightingOnly,
                            "wireframe" => crate::EViewModeIndex::BrushWireframe,
                            _ => return Err(format!("Unknown view mode {mode}")),
                        });
                        Ok(Value::Void)
                    }
                    _ => Err(format!("Unsupported world command {command}")),
                }
            }
            ("BreakHitResult", [Value::Struct(kind, pins), out @ ..])
                if kind == "HitResult" && out.len() == 15 && pins.len() == 18 =>
            {
                // Legacy graphs predate distance, the second bone name and element index.
                for (dest, index) in out
                    .iter_mut()
                    .zip([0, 1, 2, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 16, 17])
                {
                    *dest = pins[index].clone();
                }
                Ok(Value::Void)
            }
            ("BreakHitResult", [Value::Struct(kind, pins), out @ ..])
                if kind == "HitResult" && pins.len() == out.len() =>
            {
                out.clone_from_slice(pins);
                Ok(Value::Void)
            }
            ("EqualEqual_ObjectObject", [a, b]) => Ok(Value::Bool(a.identical(b))),
            ("Not_PreBool", [Value::Bool(value)]) => Ok(Value::Bool(!*value)),
            ("MakeColor", values) if values.len() == 4 => {
                let color = Value::Struct("LinearColor".into(), values.to_vec());
                Self::color(&color).map_err(|e| format!("MakeColor: {e}"))?;
                Ok(color)
            }
            ("BreakColor", [color, outputs @ ..]) if outputs.len() == 4 => {
                let channels = Self::color(color).map_err(|e| format!("BreakColor: {e}"))?;
                for (output, value) in outputs.iter_mut().zip(channels) {
                    *output = Value::Float(value)
                }
                Ok(Value::Void)
            }
            ("Multiply_FloatFloat", [Value::Float(a), Value::Float(b)]) => {
                Ok(Value::Float(*a * *b))
            }
            ("GetPlayerCameraManager", [_, Value::Int(0)]) => Ok(Value::ExternalObject(
                "PlayerCameraManager".into(),
                "PlayerCameraManager0".into(),
            )),
            ("GetActorBounds", [_, out_origin, out_extent, ..]) => {
                self.actor_bounds(out_origin, out_extent)
            }

            (method, values) => Err(format!("Unbound native {method} {values:?}")),
        }
    }

    /// Dispatch contexts through actor, timeline, light and material object identities.
    fn invoke_on(
        &mut self,
        target: &Value,
        name: &str,
        args: &mut [Value],
    ) -> Result<Value, String> {
        if matches!(target, Value::SelfObject) {
            return self.invoke(name, args);
        }
        if let Value::Object(id) = target
            && name == "GetSequencePlayer"
            && args.is_empty()
            && self.sequences.contains_key(id)
        {
            return Ok(Value::ExternalObject(
                "LevelSequencePlayer".into(),
                id.to_string(),
            ));
        }
        if let Value::ExternalObject(kind, key) = target
            && kind == "LevelSequencePlayer"
        {
            let id = key
                .parse::<i32>()
                .map_err(|e| format!("Sequence handle: {e}"))?;
            return self
                .sequences
                .get_mut(&id)
                .ok_or("Missing sequence player")?
                .invoke(name, args)
                .map_err(|e| format!("Sequence command: {e}"));
        }
        if let (Value::ExternalObject(_, key), "SetActorHiddenInGame", [Value::Bool(hidden)]) =
            (target, name, &*args)
            && key == "DefaultPawn"
        {
            self.input.hide_player = *hidden;
            return Ok(Value::Void);
        }
        if let Value::ExternalObject(kind, _) = target
            && kind == "PlayerController"
        {
            match (name, &mut *args) {
                ("SetViewTargetWithBlend", [Value::Object(id), Value::Float(0.), _, _, _]) => {
                    self.input.pointer.view = Some(*id);
                    return Ok(Value::Void);
                }
                (
                    "GetHitResultUnderCursorByChannel",
                    [Value::Int(0), Value::Bool(complex), out],
                ) => {
                    let hit = if *complex {
                        self.input.pointer.complex
                    } else {
                        self.input.pointer.simple
                    };
                    *out = hit.map_or_else(
                        || {
                            Value::Struct(
                                "HitResult".into(),
                                crate::pawn::controller::FHitResult::pins(None),
                            )
                        },
                        |hit| hit.value(),
                    );
                    return Ok(Value::Bool(hit.is_some()));
                }
                _ => {}
            }
        }
        if let Value::ExternalObject(kind, key) = target
            && kind == "ParticleSystemComponent"
        {
            let serial = key
                .parse::<u64>()
                .map_err(|e| format!("Particle handle {key}: {e}"))?;
            return self
                .particles
                .invoke(serial, name, args)
                .map_err(|e| format!("Particle method {name}: {e}"));
        }
        if let Value::Subsystem(class) = target
            && self
                .active_package()
                .is_some_and(|p| p.object(*class) == Ok("EnhancedInputLocalPlayerSubsystem"))
        {
            return self
                .enhanced_input(name, args)
                .map_err(|e| format!("Player input {name}: {e}"));
        }
        if let (Value::ExternalObject(kind, _), "Possess", [pawn]) = (target, name, &*args)
            && kind == "PlayerController"
        {
            return self
                .possess(pawn)
                .map_err(|e| format!("Controller possession: {e}"));
        }
        if let Value::ExternalObject(kind, _) = target
            && kind == "PlayerController"
            && name == "GetInputMouseDelta"
            && let [x, y] = args
        {
            *x = Value::Float(self.input.delta[0]);
            *y = Value::Float(self.input.delta[1]);
            return Ok(Value::Void);
        }
        if let Value::ExternalObject(kind, key) = target
            && name == "K2_GetActorLocation"
            && args.is_empty()
        {
            let pawn = if key == "DefaultPawn" {
                0
            } else if kind == "Character" {
                key.parse::<u64>()
                    .map_err(|e| format!("Pawn handle: {e}"))?
            } else {
                return Err(format!("Unknown actor {kind}"));
            };
            return self
                .input
                .pawn_centers
                .get(&pawn)
                .copied()
                .map(Value::Vector)
                .ok_or_else(|| format!("Missing pawn {pawn} position"));
        }
        if let Some(res) = self.invoke_external(target, name, args) {
            return res;
        }
        let Value::Object(id) = *target else {
            return Err(format!("Unknown {name} target {target:?}"));
        };
        if name == "K2_DestroyComponent"
            && matches!(&*args, [Value::SelfObject] | [Value::Object(0)] | [])
        {
            let owner = self
                .actors
                .get_mut(&self.id)
                .ok_or("Missing component owner")?;
            if id <= 0
                || !owner
                    .data
                    .fields
                    .values()
                    .any(|v| matches!(v,Value::Object(key) if *key==id))
            {
                return Err(format!("Unknown component {id}"));
            }
            if owner.removed.insert(id) && !owner.data.scene.procedural.meshes.is_empty() {
                owner.data.scene.procedural.revision += 1;
            }
            owner.data.timelines.remove(&id);
            return Ok(Value::Void);
        }
        if let ("GetOverlappingActors", [output, Value::Object(filter)]) = (name, &mut *args) {
            let mut values = core_uobject::frame::FScriptArray::empty("ObjectProperty");
            let class = if *filter == 0 {
                None
            } else {
                Some(
                    self.active_package()
                        .ok_or("No actor filter context")?
                        .object(*filter)
                        .map_err(|e| format!("Overlap filter: {e}"))?,
                )
            };
            for other in self.overlaps.actors(id) {
                let value = Value::Object(other);
                if let Some(class) = class
                    && !self
                        .is_a(&value, class)
                        .map_err(|e| format!("Filter overlap: {e}"))?
                {
                    continue;
                }
                values
                    .insert(values.values().len(), value)
                    .map_err(|e| format!("Append overlap: {e}"))?;
            }
            *output = Value::Array(values);
            return Ok(Value::Void);
        }
        if self.actors.get(&id).is_some_and(|a| a.destroyed) {
            return Err(format!("Expired actor {id}.{name}"));
        }
        if self.actors.contains_key(&id) {
            if self.layer(id, name).is_none()
                && matches!(
                    name,
                    "K2_SetActorTransform"
                        | "K2_SetActorLocation"
                        | "K2_DestroyActor"
                        | "GetTransform"
                        | "GetActorTransform"
                        | "K2_GetActorLocation"
                        | "K2_GetActorRotation"
                        | "GetVelocity"
                )
            {
                let previous = std::mem::replace(&mut self.id, id);
                let result = self.invoke(name, args);
                self.id = previous;
                return result.map_err(|e| format!("Native actor {id}.{name}: {e}"));
            }
            return self
                .dispatch(id, name, args)
                .map_err(|e| format!("Call actor: {e}"));
        }
        if let Some(owner) = self.actors.get_mut(&self.id)
            && owner.data.scene.procedural.meshes.contains_key(&id)
            && let Some(pose) = owner.data.scene.world(id)
            && let Some(value) = owner
                .data
                .scene
                .procedural
                .physics(id, pose, name, args)
                .map_err(|e| format!("Physics {id}.{name}: {e}"))?
        {
            return Ok(value);
        }
        if let ("SetMaterial", [Value::Int(index), material]) = (name, &*args) {
            let index = usize::try_from(*index).map_err(|e| format!("Material slot: {e}"))?;
            let binding = self
                .script_interface(material)
                .map_err(|e| format!("SetMaterial {id}: {e}"))?;
            let scene = &mut self
                .actors
                .get_mut(&self.id)
                .ok_or("Missing mesh owner")?
                .data
                .scene;
            if let Some(value) = binding {
                scene.materials.insert((id, index), value);
            } else {
                scene.materials.remove(&(id, index));
            }
            return Ok(Value::Void);
        }
        if self.canvases.contains_key(&id) {
            return self.invoke_canvas(id, name, args);
        }
        if matches!(
            name,
            "SetStaticMesh" | "CreateDynamicMaterialInstance" | "GetLocalBounds"
        ) {
            return self.invoke_component_ext(id, name, args);
        }
        if let Some(result) = self
            .actors
            .get_mut(&self.id)
            .and_then(|actor| actor.data.scene.invoke(id, name, args))
        {
            return result.map_err(|e| format!("Scene component {id}: {e}"));
        }
        if let Some(actor) = self.actors.get_mut(&self.id)
            && let Some(timeline) = actor.data.timelines.get_mut(&id)
        {
            if matches!(name, "SetPlaybackPosition" | "SetNewTime") {
                timeline
                    .seek(name, args, &mut actor.data.fields, &mut actor.callbacks)
                    .map_err(|e| format!("Seek timeline {id}: {e}"))?;
                return Ok(Value::Void);
            }
            return timeline
                .invoke(name, args)
                .map_err(|e| format!("Timeline {id}: {e}"));
        }
        if let Some(&index) = self.lights.get(&id) {
            let light = self
                .components
                .get_mut(index)
                .ok_or("Stale light component")?;
            return Self::light(light, name, args).map_err(|e| format!("Light {id}: {e}"));
        }
        if self.materials.contains_key(&id) || self.runtime_materials.contains_key(&id) {
            return self
                .material(id, name, args)
                .map_err(|e| format!("Material {id}: {e}"));
        }
        Err(format!("Unbound object {id} for {name}"))
    }
}

impl FActorReceiver<'_, '_> {
    /// Check ExternalObject / Subsystem dispatches cleanly before falling back to Object(id).
    fn invoke_external(
        &mut self,
        target: &Value,
        name: &str,
        args: &mut [Value],
    ) -> Option<Result<Value, String>> {
        match target {
            Value::Subsystem(class)
                if self
                    .active_package()
                    .is_some_and(|p| p.object(*class) == Ok("DataLayerSubsystem")) =>
            {
                Some(self.invoke_data_layer(name, args))
            }
            Value::ExternalObject(kind, _) if kind == "DataLayerSubsystem" => {
                Some(self.invoke_data_layer(name, args))
            }
            Value::ExternalObject(kind, _) if kind == "GameplayStatics" => {
                Some(self.invoke_gameplay_statics(name, args))
            }
            Value::ExternalObject(kind, _) if kind == "PlayerCameraManager" => match name {
                "K2_GetActorLocation" => {
                    let pos = self
                        .input
                        .pawn_centers
                        .get(&0)
                        .copied()
                        .unwrap_or([0., 0., 100.]);
                    Some(Ok(Value::Vector(pos)))
                }
                "K2_GetActorRotation" => Some(Ok(Value::Rotator([0.; 3]))),
                _ => None,
            },
            _ => None,
        }
    }

    /// Allocate a positive runtime script handle without colliding with map exports.
    fn alloc_runtime_id(&mut self) -> Result<i32, String> {
        let id = *self.next_component;
        *self.next_component = id
            .checked_sub(1)
            .filter(|next| *next > 0)
            .ok_or("Component handles exhausted")?;
        Ok(id)
    }

    /// Resolve a material or render target asset reference to a mounted package path.
    fn resolve_pkg_path(&self, value: &Value) -> Result<String, String> {
        match value {
            Value::ExternalObject(pkg, _) => Ok(pkg.clone()),
            Value::Object(idx) if *idx < 0 => self
                .active_package()
                .ok_or("Missing active package")?
                .imported_package(*idx)?
                .map(str::to_owned)
                .ok_or_else(|| format!("Unresolved package import {idx}")),
            _ => Err(format!("Unsupported asset reference {value:?}")),
        }
    }

    /// Resolve or lazy-load a TextureRenderTarget2D into the live runtime map.
    fn ensure_rt(&mut self, value: &Value) -> Result<i32, String> {
        if let Value::Object(id) = value
            && *id > 0
            && self.render_targets.contains_key(id)
        {
            return Ok(*id);
        }
        let path = self.resolve_pkg_path(value)?;
        if let Some((&id, _)) = self
            .rt_assets
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(&path))
            .map(|(k, v)| (v, k))
        {
            return Ok(id);
        }
        let mounts = ue_core::paths::FContentMounts::read(self.input_content)
            .map_err(|e| format!("RT mounts: {e}"))?;
        let file = mounts
            .resolve(&path)?
            .ok_or_else(|| format!("Missing render target asset {path}"))?;
        let bytes = std::fs::read(&file).map_err(|e| format!("Read RT {path}: {e}"))?;
        let rt = crate::texture_render_target_2d::UTextureRenderTarget2D::read(&bytes)?;
        let id = self.alloc_runtime_id()?;
        self.render_targets.insert(id, rt);
        self.rt_assets.insert(path, id);
        Ok(id)
    }

    /// Resolve or compile a material program and gather any MID parameter / RT bindings.
    fn prepare_material_draw(&mut self, material: &Value) -> Result<PreparedMaterialDraw, String> {
        let mid_id = if let Value::Object(id) = material
            && *id > 0
        {
            Some(*id)
        } else {
            None
        };
        let mat_path = match mid_id {
            Some(id) => self
                .materials
                .get(&id)
                .or_else(|| self.runtime_materials.get(&id))
                .cloned()
                .ok_or_else(|| format!("Unknown MID {id}"))?,
            None => self.resolve_pkg_path(material)?,
        };
        if !self.runtime_programs.contains_key(&mat_path) {
            let mounts = ue_core::paths::FContentMounts::read(self.input_content)?;
            let file = mounts
                .resolve(&mat_path)?
                .ok_or_else(|| format!("Missing draw material {mat_path}"))?;
            let graph = crate::material_input::FMaterialGraph::load_instance(
                &file,
                &[],
                Some(&mat_path),
                |name| mounts.resolve(name),
            )?;
            let program = graph
                .surface
                .map_err(|e| format!("Compile draw material {mat_path}: {e}"))?
                .program
                .ok_or_else(|| format!("Material {mat_path} has no uniform program"))?;
            self.runtime_programs
                .insert(mat_path.clone(), (*program).clone());
        }
        let mut scalars = BTreeMap::new();
        let mut rt_ids = BTreeMap::new();
        if let Some(id) = mid_id
            && let Some(fields) = self.parameters.get(&id).cloned()
        {
            for (k, v) in fields {
                match v {
                    Value::Float(f) if f.is_finite() => {
                        scalars.insert(k, crate::materials::FMaterialParameterValue::Scalar(f));
                    }
                    Value::Struct(ref kind, _) if kind == "LinearColor" => {
                        if let Ok(c) = Self::color(&v) {
                            scalars.insert(k, crate::materials::FMaterialParameterValue::Vector(c));
                        }
                    }
                    Value::Object(_) | Value::ExternalObject(..) => {
                        if let Ok(rt_id) = self.ensure_rt(&v) {
                            rt_ids.insert(k, rt_id);
                        }
                    }
                    _ => {}
                }
            }
        }
        Ok((mat_path, scalars, rt_ids))
    }

    /// Execute world subsystem lookup, CreateDynamicMaterialInstance, and Load/UnloadStreamLevel.
    fn invoke_world_or_mid(&mut self, name: &str, args: &mut [Value]) -> Result<Value, String> {
        match (name, &*args) {
            ("GetWorldSubsystem", [_, Value::Object(class)])
                if self
                    .active_package()
                    .is_some_and(|p| p.object(*class) == Ok("DataLayerSubsystem")) =>
            {
                Ok(Value::ExternalObject(
                    "DataLayerSubsystem".into(),
                    "DataLayerSubsystem".into(),
                ))
            }
            ("CreateDynamicMaterialInstance", [_, parent, ..]) => {
                let path = self.resolve_pkg_path(parent)?;
                let mid = self.alloc_runtime_id()?;
                self.runtime_materials.insert(mid, path);
                self.parameters.entry(mid).or_default();
                Ok(Value::Object(mid))
            }
            ("LoadStreamLevel", [_, Value::Name(level_name), Value::Bool(visible), _, latent]) => {
                let _ = crate::level_streaming::ULevelStreaming::load_stream_level(
                    self.streaming_levels,
                    level_name,
                    *visible,
                );
                let info = crate::latent::FLatentActionInfo::from_value(latent)?;
                let actor = self
                    .actors
                    .get_mut(&self.id)
                    .ok_or("Missing stream actor")?;
                actor
                    .latent
                    .add_new_action(info, crate::latent::FDelayAction::NextTick, false)?;
                Ok(Value::Void)
            }
            ("UnloadStreamLevel", [_, Value::Name(level_name), _, latent]) => {
                if let Some(entry) = self.streaming_levels.iter_mut().find(|l| {
                    l.world_asset
                        .rsplit('/')
                        .next()
                        .is_some_and(|w| w.eq_ignore_ascii_case(level_name))
                        || l.world_asset.eq_ignore_ascii_case(level_name)
                }) {
                    entry.should_be_loaded = false;
                    entry.should_be_visible = false;
                    entry.current_state = crate::level_streaming::ELevelStreamingState::Unloaded;
                }
                let info = crate::latent::FLatentActionInfo::from_value(latent)?;
                let actor = self
                    .actors
                    .get_mut(&self.id)
                    .ok_or("Missing stream actor")?;
                actor
                    .latent
                    .add_new_action(info, crate::latent::FDelayAction::NextTick, false)?;
                Ok(Value::Void)
            }
            _ => Err(format!("Unsupported world/mid call {name} {args:?}")),
        }
    }

    /// Dispatch UKismetRenderingLibrary calls against runtime render targets.
    fn invoke_render_target(&mut self, name: &str, args: &mut [Value]) -> Result<Value, String> {
        use crate::kismet_rendering::UKismetRenderingLibrary as KRL;
        use crate::texture_render_target_2d::ETextureRenderTargetFormat;
        match (name, &mut *args) {
            (
                "CreateRenderTarget2D",
                [
                    _,
                    Value::Int(w),
                    Value::Int(h),
                    Value::Int(fmt),
                    col,
                    Value::Bool(mips),
                    Value::Bool(uav),
                ],
            ) => {
                let rt = KRL::create_render_target_2d(
                    *w,
                    *h,
                    ETextureRenderTargetFormat::from_byte(*fmt)?,
                    Self::color(col)?,
                    *mips,
                    *uav,
                )?;
                let id = self.alloc_runtime_id()?;
                self.render_targets.insert(id, rt);
                Ok(Value::Object(id))
            }
            ("ClearRenderTarget2D", [_, target, col]) => {
                let id = self.ensure_rt(target)?;
                let clear = Self::color(col)?;
                KRL::clear_render_target_2d(
                    self.render_targets.get_mut(&id).ok_or("Missing RT")?,
                    clear,
                )?;
                Ok(Value::Void)
            }
            ("ReleaseRenderTarget2D", [target]) => {
                if let Ok(id) = self.ensure_rt(target)
                    && let Some(rt) = self.render_targets.get_mut(&id)
                {
                    KRL::release_render_target_2d(rt);
                }
                Ok(Value::Void)
            }
            ("ResizeRenderTarget2D", [target, Value::Int(w), Value::Int(h)]) => {
                let id = self.ensure_rt(target)?;
                KRL::resize_render_target_2d(
                    self.render_targets.get_mut(&id).ok_or("Missing RT")?,
                    *w,
                    *h,
                )?;
                Ok(Value::Void)
            }
            ("DrawMaterialToRenderTarget", [_, target, material]) => {
                self.draw_rt_quad(target, material)
            }
            ("BeginDrawCanvasToRenderTarget" | "EndDrawCanvasToRenderTarget", sub) => {
                self.invoke_canvas_scope(name, sub)
            }
            _ => Err(format!("Unsupported render target call {name} {args:?}")),
        }
    }

    /// Execute DrawMaterialToRenderTarget with resolved RT texture references.
    fn draw_rt_quad(&mut self, target: &Value, material: &Value) -> Result<Value, String> {
        let rt_id = self.ensure_rt(target)?;
        let (mat_path, scalars, rt_ids) = self.prepare_material_draw(material)?;
        let mut dst = self
            .render_targets
            .remove(&rt_id)
            .ok_or("Missing draw RT")?;
        let mut refs = BTreeMap::new();
        for (k, id) in rt_ids {
            if let Some(tex) = self.render_targets.get(&id) {
                refs.insert(k, tex);
            }
        }
        let prog = &self.runtime_programs[&mat_path];
        let res = crate::kismet_rendering::UKismetRenderingLibrary::draw_material_to_render_target(
            &mut dst, prog, &scalars, &refs, 0.,
        );
        self.render_targets.insert(rt_id, dst);
        res?;
        Ok(Value::Void)
    }

    /// Open or close a UCanvas drawing scope bound to a UTextureRenderTarget2D.
    fn invoke_canvas_scope(&mut self, name: &str, args: &mut [Value]) -> Result<Value, String> {
        use crate::kismet_rendering::UKismetRenderingLibrary as KRL;
        match (name, args) {
            ("BeginDrawCanvasToRenderTarget", [_, target, out_canvas, out_size, out_ctx]) => {
                let rt_id = self.ensure_rt(target)?;
                let rt = self.render_targets.get(&rt_id).ok_or("Missing Canvas RT")?;
                let (canvas, (w, h), _) = KRL::begin_draw_canvas_to_render_target(rt, rt_id)?;
                let canvas_id = self.alloc_runtime_id()?;
                self.canvases.insert(canvas_id, (rt_id, canvas));
                *out_canvas = Value::Object(canvas_id);
                *out_size = Value::Vector2([f64::from(w), f64::from(h)]);
                *out_ctx = Value::Struct(
                    "DrawToRenderTargetContext".into(),
                    vec![Value::Object(rt_id)],
                );
                Ok(Value::Void)
            }
            ("EndDrawCanvasToRenderTarget", [_, Value::Struct(_, fields)]) => {
                if let Some(Value::Object(rt_id)) = fields.first()
                    && let Some(rt) = self.render_targets.get_mut(rt_id)
                {
                    let mut ctx = crate::canvas_render_target_2d::FDrawToRenderTargetContext {
                        render_target_id: *rt_id,
                        active: true,
                    };
                    KRL::end_draw_canvas_to_render_target(rt, &mut ctx);
                }
                Ok(Value::Void)
            }
            _ => Err(format!("Unsupported canvas scope call {name}")),
        }
    }

    /// Execute UCanvas methods such as K2_DrawMaterial onto the bound render target.
    fn invoke_canvas(
        &mut self,
        canvas_id: i32,
        name: &str,
        args: &[Value],
    ) -> Result<Value, String> {
        let rt_id = self.canvases.get(&canvas_id).ok_or("Missing canvas")?.0;
        let [
            mat,
            Value::Vector2(pos),
            Value::Vector2(size),
            Value::Vector2(uv_pos),
            Value::Vector2(uv_size),
            Value::Float(rot),
            Value::Vector2(pivot),
        ] = args
        else {
            return Err(format!("Unsupported Canvas.{name} {args:?}"));
        };
        if name != "K2_DrawMaterial" {
            return Err(format!("Unsupported Canvas method {name}"));
        }
        let (mat_path, scalars, rt_ids) = self.prepare_material_draw(mat)?;
        let mut dst = self
            .render_targets
            .remove(&rt_id)
            .ok_or("Missing Canvas RT")?;
        let mut refs = BTreeMap::new();
        for (k, id) in rt_ids {
            if let Some(tex) = self.render_targets.get(&id) {
                refs.insert(k, tex);
            }
        }
        let prog = &self.runtime_programs[&mat_path];
        let mut canvas = self.canvases.remove(&canvas_id).ok_or("Missing canvas")?.1;
        let res = crate::kismet_rendering::UKismetRenderingLibrary::canvas_draw_material(
            &mut canvas,
            &mut dst,
            prog,
            &scalars,
            &refs,
            [pos[0] as f32, pos[1] as f32],
            [size[0] as f32, size[1] as f32],
            [uv_pos[0] as f32, uv_pos[1] as f32],
            [uv_size[0] as f32, uv_size[1] as f32],
            *rot,
            [pivot[0] as f32, pivot[1] as f32],
            0.,
        );
        self.canvases.insert(canvas_id, (rt_id, canvas));
        self.render_targets.insert(rt_id, dst);
        res?;
        Ok(Value::Void)
    }

    /// Execute SetStaticMesh, CreateDynamicMaterialInstance, and GetLocalBounds on components.
    fn invoke_component_ext(
        &mut self,
        comp_id: i32,
        name: &str,
        args: &mut [Value],
    ) -> Result<Value, String> {
        match (name, args) {
            ("SetStaticMesh", [mesh_val]) => {
                let path = self.resolve_pkg_path(mesh_val)?;
                self.mesh_overrides.insert((self.id, comp_id), path);
                Ok(Value::Bool(true))
            }
            ("CreateDynamicMaterialInstance", [Value::Int(slot), mat_val, ..]) => {
                let slot_idx = usize::try_from(*slot).map_err(|_| "Negative material slot")?;
                let path = if matches!(mat_val, Value::Object(0)) {
                    let owner = &self.actors[&self.id];
                    self.world
                        .and_then(|w| w.geometry.as_ref())
                        .and_then(|s| s.components.get(owner.data.scene.slot))
                        .and_then(Option::as_ref)
                        .and_then(|m| {
                            m.component_material_slots(comp_id, slot_idx)
                                .first()
                                .copied()
                        })
                        .and_then(|idx| {
                            self.world?.geometry.as_ref()?.components[owner.data.scene.slot]
                                .as_ref()?
                                .binding(idx)?
                                .material
                                .clone()
                        })
                        .ok_or("Missing source material for CreateDynamicMaterialInstance")?
                } else {
                    self.resolve_pkg_path(mat_val)?
                };
                let mid = self.alloc_runtime_id()?;
                self.runtime_materials.insert(mid, path.clone());
                self.parameters.entry(mid).or_default();
                if let Ok(binding) = self.script_materials.resolve(&path) {
                    let scene = &mut self
                        .actors
                        .get_mut(&self.id)
                        .ok_or("Missing actor")?
                        .data
                        .scene;
                    scene.materials.insert((comp_id, slot_idx), binding);
                }
                Ok(Value::Object(mid))
            }
            ("GetLocalBounds", [out_min, out_max]) => {
                self.component_local_bounds(comp_id, out_min, out_max)
            }
            _ => Err(format!("Unsupported component call {name}")),
        }
    }

    /// Compute local-space axis-aligned mesh bounds for a StaticMeshComponent.
    fn component_local_bounds(
        &self,
        comp_id: i32,
        out_min: &mut Value,
        out_max: &mut Value,
    ) -> Result<Value, String> {
        let owner = self.actors.get(&self.id).ok_or("Missing bounds owner")?;
        let pose = owner
            .data
            .scene
            .world(comp_id)
            .unwrap_or(owner.data.scene.parent);
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        if let Some(faces) = self
            .world
            .and_then(|w| w.geometry.as_ref())
            .and_then(|s| s.components.get(owner.data.scene.slot))
            .and_then(Option::as_ref)
            .and_then(|m| m.component_faces(comp_id))
        {
            for p in faces.iter().flatten() {
                let local = pose.inverse_position([p[0].into(), p[1].into(), p[2].into()]);
                for k in 0..3 {
                    lo[k] = lo[k].min(local[k]);
                    hi[k] = hi[k].max(local[k]);
                }
            }
        }
        if !lo[0].is_finite() {
            lo = [-50.; 3];
            hi = [50.; 3];
        }
        *out_min = Value::Vector(lo);
        *out_max = Value::Vector(hi);
        Ok(Value::Void)
    }

    /// Compute actor world-space origin and half-extents for UKismetSystemLibrary::GetActorBounds.
    fn actor_bounds(
        &self,
        out_origin: &mut Value,
        out_extent: &mut Value,
    ) -> Result<Value, String> {
        let owner = self
            .actors
            .get(&self.id)
            .ok_or("Missing actor bounds owner")?;
        let slot = owner.data.scene.slot;
        if let Some(part) = self.world.and_then(|w| w.partition.as_ref())
            && let Some(desc) = part.actors.get(slot)
            && let Some(b) = desc.runtime.as_ref().or(desc.editor.as_ref())
        {
            let pose = part
                .transforms
                .get(slot)
                .copied()
                .unwrap_or(owner.data.scene.parent);
            let (c, dims) = b.world_box(pose);
            *out_origin = Value::Vector(c);
            *out_extent = Value::Vector(dims.map(|d| d * 0.5));
            return Ok(Value::Void);
        }
        *out_origin = Value::Vector(owner.data.scene.parent.translation);
        *out_extent = Value::Vector([50.; 3]);
        Ok(Value::Void)
    }

    /// Execute DataLayerSubsystem::SetDataLayerRuntimeState and related queries.
    fn invoke_data_layer(&mut self, name: &str, args: &[Value]) -> Result<Value, String> {
        let Some(mgr) = self.data_layer_manager.as_mut() else {
            return Err("DataLayerManager unavailable".into());
        };
        match (name, args) {
            ("SetDataLayerRuntimeState", [dl, Value::Int(state), Value::Bool(recursive)]) => {
                let target = match dl {
                    Value::Struct(k, fields) if k == "ActorDataLayer" => {
                        let Some(Value::Name(n)) = fields.first() else {
                            return Err("Malformed ActorDataLayer".into());
                        };
                        n.clone()
                    }
                    Value::ExternalObject(pkg, _) => pkg.clone(),
                    _ => return Err(format!("Unsupported DataLayer ref {dl:?}")),
                };
                let parsed = crate::data_layer_instance::EDataLayerRuntimeState::from_byte(*state)?;
                let ok = mgr.set_data_layer_runtime_state(&target, parsed, *recursive)?;
                Ok(Value::Bool(ok))
            }
            ("GetDataLayerRuntimeState", [dl]) => {
                let target = match dl {
                    Value::Struct(k, fields) if k == "ActorDataLayer" => {
                        let Some(Value::Name(n)) = fields.first() else {
                            return Err("Malformed ActorDataLayer".into());
                        };
                        n.as_str()
                    }
                    Value::ExternalObject(pkg, _) => pkg.as_str(),
                    _ => return Err(format!("Unsupported DataLayer query {dl:?}")),
                };
                Ok(Value::Int(mgr.get_effective_runtime_state(target) as i32))
            }
            _ => Err(format!("Unsupported DataLayerSubsystem.{name}")),
        }
    }

    /// Execute GameplayStatics methods such as ApplyPointDamage.
    fn invoke_gameplay_statics(&mut self, name: &str, args: &[Value]) -> Result<Value, String> {
        if name != "ApplyPointDamage" {
            return Err(format!("Unsupported GameplayStatics.{name}"));
        }
        let [
            target,
            Value::Float(dmg),
            Value::Vector(dir),
            hit,
            instigator,
            causer,
            kind,
        ] = args
        else {
            return Err(format!("Invalid ApplyPointDamage {args:?}"));
        };
        if !dmg.is_finite() {
            return Err("Nonfinite point damage".into());
        }
        if *dmg == 0. || matches!(target, Value::Object(0)) {
            return Ok(Value::Float(0.));
        }
        if let Value::Object(id) = target
            && self.actors.get(id).is_some_and(|a| !a.destroyed)
            && self.layer(*id, "ReceivePointDamage").is_some()
        {
            let loc = Value::Vector([0.; 3]);
            let norm = Value::Vector([0., 0., 1.]);
            let mut event = [
                Value::Float(*dmg),
                kind.clone(),
                loc,
                norm,
                Value::Object(0),
                Value::Name("None".into()),
                Value::Vector(*dir),
                instigator.clone(),
                causer.clone(),
                hit.clone(),
            ];
            self.dispatch(*id, "ReceivePointDamage", &mut event)?;
        }
        Ok(Value::Float(*dmg))
    }

    /// Dispatch UKismetSystemLibrary::LineTraceSingle against active level geometry.
    fn invoke_line_trace(&self, args: &mut [Value]) -> Result<Value, String> {
        let [_, Value::Vector(start), Value::Vector(end), ..] = &*args else {
            return Err("Invalid LineTraceSingle args".into());
        };
        let complex = matches!(args.get(4), Some(Value::Bool(true)));
        let ignore_self = matches!(args.get(8), Some(Value::Bool(true)));
        let hit_opt = if let Some(world) = self.world
            && let Some(ray) =
                crate::scene_query::FPhysicsRay::segment(*start, *end, "Visibility", complex)
        {
            world.line_trace_single_by_channel(&ray, |id| !ignore_self || id != self.id)
        } else {
            None
        };
        let val = match hit_opt {
            Some(h) => h.result.placed(h.actor, h.component, false),
            None => Value::Struct(
                "HitResult".into(),
                crate::pawn::controller::FHitResult::pins(None),
            ),
        };
        if let Some(out) = args.get_mut(7) {
            *out = val;
        }
        Ok(Value::Bool(hit_opt.is_some()))
    }
}
