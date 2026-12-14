use super::FScriptActor;
use crate::local_light::ULocalLightComponent;
use core_uobject::frame::{FScriptClass, ScriptObject, Value};
use std::collections::BTreeMap;

pub(super) struct FActorReceiver<'a, 'b> {
    pub id: i32,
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
    pub stack: Vec<(i32, usize)>,
}

impl FActorReceiver<'_, '_> {
    /// Locate the package responsible for native argument layouts and component templates.
    fn active_package(&self) -> Option<&core_uobject::package::FPackage> {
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
        if self.stack.len() >= 48 || self.stack.contains(&(id, layer)) {
            return Err(format!("Reentrant class event {id}.{name}"));
        }
        let actor = self.actors.get_mut(&id).ok_or("Missing actor")?;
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
        result.map_err(|e| format!("Actor {id}.{name}: {e}"))
    }

    /// Search most-derived first, leaving final calls local to their original package.
    fn layer(&self, id: i32, name: &str) -> Option<usize> {
        let actor = self.actors.get(&id)?;
        self.classes
            .get(&actor.data.class)?
            .iter()
            .rposition(|class| class.implements(name))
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
        match (name, value) {
            ("SetVectorParameterValue", _) => {
                Self::color(value).map_err(|e| format!("Vector {parameter}: {e}"))?;
            }
            ("SetScalarParameterValue", Value::Float(x)) if x.is_finite() => {}
            _ => return Err(format!("Unsupported material call {name} {parameter}")),
        }
        let fields = self.parameters.entry(id).or_default();
        let key = fields
            .keys()
            .find(|key| key.eq_ignore_ascii_case(parameter))
            .cloned()
            .unwrap_or_else(|| parameter.clone());
        fields.insert(key, value.clone());
        Ok(Value::Void)
    }
}

impl ScriptObject for FActorReceiver<'_, '_> {
    const OUTPUTS: &'static [(&'static str, &'static [usize])] = &[
        ("K2_SetActorTransform", &[2]),
        ("K2_AddActorLocalRotation", &[2]),
        ("BreakRotator", &[1, 2, 3]),
        ("GetOverlappingActors", &[0]),
        ("GetAllActorsOfClass", &[2]),
        ("Array_Get", &[2]),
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
            _ => Err(format!("Invalid property target {target:?}.{name}")),
        }
    }

    /// Forward native movement property assignments from nested Blueprint contexts.
    fn set_property_on(&mut self, target: &Value, name: &str, value: Value) -> Result<(), String> {
        match (target, name, value) {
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
        if let Some(value) = crate::kismet_math::UKismetMathLibrary::invoke(name, args) {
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
                for (&id, actor) in self.actors.iter() {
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
                        && (self.actors.contains_key(index)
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
        let Value::Object(id) = *target else {
            return Err(format!("Unknown {name} target {target:?}"));
        };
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
        if self.actors.contains_key(&id) {
            if self.layer(id, name).is_none()
                && matches!(
                    name,
                    "K2_SetActorTransform"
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
        if let ("SetMaterial", [Value::Int(index), Value::Object(material)]) = (name, &*args) {
            let index = usize::try_from(*index).map_err(|e| format!("Material slot: {e}"))?;
            let binding = if *material == 0 {
                None
            } else {
                let package = self
                    .active_package()
                    .ok_or("Missing material import context")?;
                let path = package
                    .imported_package(*material)
                    .map_err(|e| format!("Material package: {e}"))?
                    .ok_or("Null material package")?
                    .to_owned();
                Some(
                    self.script_materials
                        .resolve(&path)
                        .map_err(|e| format!("SetMaterial {id}: {e}"))?,
                )
            };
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
        if let Some(result) = self
            .actors
            .get_mut(&self.id)
            .and_then(|actor| actor.data.scene.invoke(id, name, args))
        {
            return result.map_err(|e| format!("Scene component {id}: {e}"));
        }
        if let Some(timeline) = self
            .actors
            .get_mut(&self.id)
            .and_then(|actor| actor.data.timelines.get_mut(&id))
        {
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
        if self.materials.contains_key(&id) {
            return self
                .material(id, name, args)
                .map_err(|e| format!("Material {id}: {e}"));
        }
        Err(format!("Unbound object {id} for {name}"))
    }
}
