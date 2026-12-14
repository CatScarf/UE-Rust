use super::{
    ACharacter, FPlayerScriptState, FQuat, FVector, UCharacterMovementComponent, UUserWidget, Value,
};
use core_uobject::frame::ScriptObject;
use ue_engine::pawn::controller::FHitResult;

pub(super) struct FPlayerReceiver<'a, 'b> {
    pub state: &'a mut FPlayerScriptState<'b>,
    pub character: &'a mut ACharacter,
    pub movement: &'a mut UCharacterMovementComponent,
    pub world: &'a ue_engine::UWorld,
    pub camera: FVector,
    pub camera_rotation: FVector,
    pub scaled: bool,
}

impl FPlayerReceiver<'_, '_> {
    /// Bind a dynamic timer delegate to the current Blueprint receiver.
    fn timer(&mut self, args: &[Value]) -> Result<Value, String> {
        let [
            Value::Struct(kind, fields),
            Value::Float(rate),
            Value::Bool(looping),
            Value::Bool(single),
            Value::Float(delay),
            Value::Float(variance),
        ] = args
        else {
            return Err(format!("Invalid timer arguments {args:?}"));
        };
        let [Value::SelfObject, Value::Name(method)] = fields.as_slice() else {
            return Err("Expected object-local timer".into());
        };
        if kind != "ScriptDelegate" || *variance != 0. {
            return Err(format!("Unsupported {kind} timer variance {variance}"));
        }
        let id = self
            .state
            .timers
            .set_timer(method, *rate, *looping, *single, *delay)
            .map_err(|e| format!("Set timer {method}: {e}"))?;
        Ok(Value::Struct("TimerHandle".into(), vec![Value::Int(id)]))
    }

    /// Convert the trace channel and populate the reflected hit's output reference.
    fn trace(&self, args: &mut [Value]) -> Result<Value, String> {
        let [
            Value::SelfObject,
            Value::Vector(start),
            Value::Vector(end),
            Value::Int(channel),
            Value::Bool(complex),
            Value::Array(ignored),
            _,
            out,
            ..,
        ] = args
        else {
            return Err(format!("Invalid trace {args:?}"));
        };
        let result = self
            .state
            .level
            .trace_world(self.world, *start, *end, *channel, *complex, |id| {
                !ignored.values().contains(&Value::Object(id))
            })
            .map_err(|e| format!("World trace {channel}: {e}"))?;
        *out = result.map_or_else(
            || Value::Struct("HitResult".into(), FHitResult::pins(None)),
            |hit| hit.value(),
        );
        Ok(Value::Bool(result.is_some()))
    }

    /// Resolve a component property by its declaring class's object reference.
    fn component(&self, id: i32, field: &str) -> bool {
        self.state.properties.get(field) == Some(&Value::Object(id))
    }
}

impl ScriptObject for FPlayerReceiver<'_, '_> {
    const OUTPUTS: &'static [(&'static str, &'static [usize])] = &[
        ("BreakHitResult", FHitResult::OUTPUTS),
        ("LineTraceSingle", &[7]),
        ("OnPlayerHover", &[1]),
    ];

    /// Retrieve the current value of a generated pawn variable.
    fn property(&self, name: &str) -> Result<Value, String> {
        self.state
            .properties
            .get(name)
            .cloned()
            .ok_or_else(|| format!("Missing pawn field {name}"))
    }

    /// Preserve generated state between input delegates and timer callbacks.
    fn set_property(&mut self, path: &[&str], value: Value) -> Result<(), String> {
        let [name] = path else {
            return Err(format!("Unsupported nested pawn assignment {path:?}"));
        };
        self.state.properties.insert((*name).into(), value);
        Ok(())
    }

    /// Apply movement settings through the live movement component.
    fn set_property_on(&mut self, target: &Value, name: &str, value: Value) -> Result<(), String> {
        if let (Value::Object(id), "MaxWalkSpeed", Value::Float(speed)) = (target, name, &value)
            && self.component(*id, "CharacterMovement")
            && speed.is_finite()
            && *speed >= 0.
        {
            self.movement.max_walk_speed = (*speed).into();
            return Ok(());
        }
        Err(format!("Unbound component field {target:?}.{name}"))
    }

    /// Check object-to-interface casts against inherited declarations.
    fn is_a(&self, target: &Value, class: &str) -> Result<bool, String> {
        match target {
            Value::Object(id) => Ok(*id != 0 && self.state.level.implements_interface(*id, class)),
            _ => Err(format!("Unrecognized cast {target:?} to {class}")),
        }
    }

    /// Dispatch the player graph's native gameplay and math operations.
    fn invoke(&mut self, name: &str, args: &mut [Value]) -> Result<Value, String> {
        match (name, &mut *args) {
            ("K2_SetTimerDelegate", _) => self.timer(args).map_err(|e| format!("Timer: {e}")),
            ("LineTraceSingle", _) => self.trace(args).map_err(|e| format!("Trace: {e}")),
            ("K2_GetActorRotation", []) => Ok(Value::Rotator([0., self.character.yaw, 0.])),
            ("GetPlayerCameraManager", [Value::SelfObject, Value::Int(0)]) => Ok(
                Value::ExternalObject("PlayerCameraManager".into(), "LocalPlayer".into()),
            ),
            ("BreakHitResult", [Value::Struct(kind, pins), outputs @ ..])
                if kind == "HitResult" && pins.len() == outputs.len() =>
            {
                outputs.clone_from_slice(pins);
                Ok(Value::Void)
            }
            ("IsValid", [value]) => Ok(Value::Bool(!matches!(
                value,
                Value::Object(0) | Value::Void
            ))),
            ("DoesImplementInterface", [target, Value::Object(index)]) => {
                let class = self
                    .state
                    .class
                    .package
                    .object(*index)
                    .map_err(|e| format!("Interface {index}: {e}"))?;
                self.is_a(target, class)
                    .map(Value::Bool)
                    .map_err(|e| format!("Interface {class}: {e}"))
            }
            ("EqualEqual_ObjectObject", [a, b]) => Ok(Value::Bool(a.identical(b))),
            ("Multiply_VectorFloat", [Value::Vector(v), Value::Double(scale)]) => {
                Ok(Value::Vector(v.map(|x| x * *scale)))
            }
            ("Add_VectorVector", [Value::Vector(a), Value::Vector(b)]) => {
                Ok(Value::Vector(std::array::from_fn(|i| a[i] + b[i])))
            }
            ("Lerp", [Value::Double(a), Value::Double(b), Value::Double(t)]) => {
                Ok(Value::Double(*a + (*b - *a) * *t))
            }
            (
                "ReportNoiseEvent",
                [
                    _,
                    Value::Vector(position),
                    Value::Float(loudness),
                    _,
                    Value::Float(range),
                    _,
                ],
            ) => {
                self.state.noise.push((*position, *loudness, *range));
                Ok(Value::Void)
            }
            ("AddControllerPitchInput" | "AddControllerYawInput", [Value::Float(delta)])
                if self.scaled =>
            {
                let scale = if name == "AddControllerPitchInput" {
                    -2.5
                } else {
                    2.5
                };
                self.character
                    .invoke(name, &mut [Value::Float(*delta * scale)])
                    .map_err(|e| format!("Scaled input: {e}"))
            }
            _ => self
                .character
                .invoke(name, args)
                .map_err(|e| format!("Character native {name}: {e}")),
        }
    }

    /// Route explicit contexts to cameras, widget instances, components or level actors.
    fn invoke_on(
        &mut self,
        target: &Value,
        name: &str,
        args: &mut [Value],
    ) -> Result<Value, String> {
        if let Value::ExternalObject(kind, _) = target
            && kind == "PlayerCameraManager"
        {
            return match name {
                "K2_GetActorLocation" => Ok(Value::Vector(self.camera)),
                "K2_GetActorRotation" => Ok(Value::Rotator(self.camera_rotation)),
                _ => Err(format!("Unsupported camera call {name}")),
            };
        }
        let Value::Object(id) = *target else {
            return Err(format!("Invalid target {target:?} for {name}"));
        };
        if id < 0
            && self.state.class.package.object(id) == Ok("Default__WidgetBlueprintLibrary")
            && let ("Create", [Value::SelfObject, Value::Object(widget), _]) = (name, &*args)
        {
            let class = self
                .state
                .widgets
                .get(widget)
                .ok_or_else(|| format!("Missing widget class {widget}"))?;
            self.state.active.insert(
                *widget,
                UUserWidget::create(class).map_err(|e| format!("Create widget: {e}"))?,
            );
            return Ok(Value::Object(*widget));
        }
        if let Some(widget) = self.state.active.get_mut(&id) {
            return widget
                .invoke(name, args)
                .map_err(|e| format!("Widget {id}: {e}"));
        }
        if let Some(timeline) = self.state.timelines.get_mut(&id) {
            return timeline
                .invoke(name, args)
                .map_err(|e| format!("Timeline {id}: {e}"));
        }
        if let Some((index, camera)) = &mut self.state.camera
            && *index == id
        {
            match (name, &*args) {
                ("SetFieldOfView", [Value::Float(fov)]) if *fov > 0. && *fov < 180. => {
                    camera.field_of_view = *fov
                }
                ("SetPostProcessBlendWeight", [Value::Float(weight)]) if weight.is_finite() => {
                    camera.post_process_blend_weight = *weight
                }
                _ => return Err(format!("Invalid camera method {name}")),
            }
            return Ok(Value::Void);
        }
        if self.component(id, "Mesh") && name == "K2_GetComponentLocation" {
            let offset =
                FQuat::from_rotator([0., self.character.yaw, 0.]).rotate(self.state.mesh_offset);
            return Ok(Value::Vector(std::array::from_fn(|i| {
                self.movement.position[i] + offset[i]
            })));
        }
        if let ("ActorHasTag", [Value::Name(tag)]) = (name, &*args) {
            return Ok(Value::Bool(self.state.level.actor_has_tag(id, tag)));
        }
        self.state
            .level
            .process_event_mut(id, name, args)
            .map_err(|e| format!("Player interface {name}: {e}"))
    }
}
