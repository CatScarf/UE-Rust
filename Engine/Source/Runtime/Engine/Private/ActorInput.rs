use super::FLevelScriptRuntime;
use crate::input_delegate_binding::{EInputEvent, FBlueprintInputDelegateBinding, FInputBinding};
use crate::input_settings::FInputChord;
use crate::player_input::UPlayerInput;
use core_uobject::{
    frame::{FGeneratedClassData, Value},
    property::FPropertyTag,
};

#[derive(Clone, Default)]
pub(super) struct FActorInputBinding {
    delegates: Vec<FBlueprintInputDelegateBinding>,
    pub priority: i32,
    pub auto_receive: bool,
    pub block: bool,
}

impl FActorInputBinding {
    /// Resolve the serialized auto-receive enum for the first local player.
    pub(super) fn player_zero(
        package: &core_uobject::package::FPackage,
        field: &FPropertyTag<'_>,
    ) -> Result<bool, String> {
        if let [index] = field.data {
            return Ok(*index == 1);
        }
        let name = package
            .names
            .resolve(&mut ue_core::archive::FArchive::new(field.data))
            .map_err(|e| format!("Receive input enum: {e}"))?;
        Ok(name.rsplit("::").next() == Some("Player0"))
    }

    /// Gather input declarations in inheritance order, replacing only matching parent chords.
    pub(super) fn load(layers: &[FGeneratedClassData]) -> Result<Self, String> {
        let mut result = Self::default();
        for layer in layers {
            let incoming = FBlueprintInputDelegateBinding::load(layer)
                .map_err(|e| format!("Input declarations {}: {e}", layer.package_name))?;
            if !incoming.is_empty() {
                let cdo = layer
                    .package
                    .class_default_object(layer.owner)
                    .map_err(|e| format!("Input owner {}: {e}", layer.package_name))?;
                for field in FPropertyTag::read(&layer.bytes, &layer.package, cdo)
                    .map_err(|e| format!("Input defaults: {e}"))?
                {
                    if field.name == "AutoReceiveInput" {
                        result.auto_receive = Self::player_zero(&layer.package, &field)
                            .map_err(|e| format!("Class input: {e}"))?;
                    }
                }
            }
            for item in &incoming {
                if item.override_parent {
                    result
                        .delegates
                        .retain(|old| old.input != item.input || old.function == "None")
                }
            }
            result.delegates.extend(incoming);
        }
        Ok(result)
    }

    /// Match a digital key or action using the most specific chord enabled for this frame.
    fn matches(
        &self,
        input: &UPlayerInput,
        chord: &FInputChord,
        edge: EInputEvent,
        paused: bool,
    ) -> (Vec<String>, bool) {
        let mut best = 0;
        let mut calls = Vec::new();
        let mut consumed = false;
        for item in &self.delegates {
            if paused && !item.paused {
                continue;
            }
            let rank = match &item.input {
                FInputBinding::Key(key, event) if *event == edge && key.matches(chord) => {
                    Some(key.specificity())
                }
                FInputBinding::Action(name, event) if *event == edge => {
                    input.settings.actions.get(name).and_then(|keys| {
                        keys.iter()
                            .filter(|key| key.matches(chord))
                            .map(FInputChord::specificity)
                            .max()
                    })
                }
                _ => None,
            };
            let Some(rank) = rank else { continue };
            if rank > best {
                best = rank;
                calls.clear();
                consumed = false;
            }
            if rank == best {
                consumed |= item.consume;
                if item.function != "None" {
                    calls.push(item.function.clone())
                }
            }
        }
        (calls, consumed)
    }
}

pub struct FScreenMessage {
    pub text: String,
    pub color: [f32; 4],
    pub remaining: f32,
    pub key: Option<String>,
}

#[derive(Default)]
pub(super) struct FActorInputStack {
    pub contexts: Vec<(String, i32)>,
    pub injections: Vec<(String, [f64; 3])>,
    pub pointer: super::pointer::FPointerState,
    actors: Vec<(i32, i32)>,
    pub delta: [f32; 2],
    pub controlled: Option<i32>,
    pub damage: Vec<[Value; 4]>,
    pub messages: Vec<FScreenMessage>,
    pub pawn_centers: std::collections::BTreeMap<u64, [f64; 3]>,
    pub default_class: Option<String>,
    pub max_walk_speed: Option<f64>,
    pub cinematic: bool,
    pub hide_player: bool,
    pub hide_hud: bool,
    pub ignore_move: bool,
    pub ignore_look: bool,
}

impl FActorInputStack {
    /// Update message lifetimes independently of the number of views painted.
    pub fn advance_messages(&mut self, dt: f32) {
        self.messages.retain_mut(|m| {
            m.remaining -= dt;
            m.remaining > 0.
        })
    }
    /// Clear per-play input state while retaining the spawned character class.
    pub fn reset(&mut self) {
        let default_class = self.default_class.take();
        *self = Self {
            default_class,
            ..Default::default()
        };
    }

    /// Push the latest component above equal-priority entries and remove stale registrations.
    pub fn set_enabled(&mut self, id: i32, priority: i32, enabled: bool) {
        self.actors.retain(|entry| entry.0 != id);
        if enabled {
            let index = self.actors.partition_point(|entry| entry.1 <= priority);
            self.actors.insert(index, (id, priority));
        }
    }
}

impl FLevelScriptRuntime<'_> {
    /// Read mapping contexts managed by placed actor graphs.
    pub fn mapping_contexts(&self) -> &[(String, i32)] {
        &self.input.contexts
    }

    /// Consume one-frame injections submitted by local input subsystem calls.
    pub fn take_input_injections(&mut self) -> Vec<(String, [f64; 3])> {
        std::mem::take(&mut self.input.injections)
    }

    /// Enumerate active input receivers from highest priority down to the first blocker.
    pub fn input_receivers(&self) -> Vec<i32> {
        let mut result = Vec::new();
        for &(id, _) in self.input.actors.iter().rev() {
            if let Some(actor) = self.actors.get(&id).filter(|a| !a.destroyed) {
                result.push(id);
                if actor.data.input.block {
                    break;
                }
            }
        }
        result
    }

    /// Enumerate the generated class packages attached to a placed input receiver.
    pub fn input_layers(&self, id: i32) -> Option<&[FGeneratedClassData]> {
        let actor = self.actors.get(&id)?;
        self.sources.get(&actor.data.class).map(Vec::as_slice)
    }

    /// Transfer pending generic damage events to the separately owned pawn script.
    pub fn take_pawn_damage(&mut self) -> Vec<[Value; 4]> {
        std::mem::take(&mut self.input.damage)
    }

    /// Return active on-screen debug messages in insertion order.
    pub fn screen_messages(&self) -> &[FScreenMessage] {
        &self.input.messages
    }
    /// Read a value as exposed by the running generated class.
    pub fn actor_property(&self, id: i32, name: &str) -> Option<&Value> {
        self.actors.get(&id)?.data.fields.get(name)
    }
    /// Dispatch enabled level input components before lower priority pawn bindings.
    pub fn process_input(
        &mut self,
        input: &mut UPlayerInput,
        paused: bool,
    ) -> Result<usize, String> {
        self.input.delta = input.mouse_axes();
        if self.input.actors.is_empty() {
            return Ok(0);
        }
        let mut events = input.take_events();
        let mut count = 0;
        let stack = self.input.actors.clone();
        for &(id, _) in stack.iter().rev() {
            if !self.actor_alive(id) {
                continue;
            }
            let binding = &self
                .actors
                .get(&id)
                .ok_or("Missing enabled input actor")?
                .data
                .input;
            let mut pending = Vec::new();
            events.retain(|(chord, edge)| {
                let (functions, consumed) = binding.matches(input, chord, *edge, paused);
                for function in functions {
                    pending.push((
                        function,
                        Value::Struct("Key".into(), vec![Value::Name(chord.key.clone())]),
                    ))
                }
                !consumed
            });
            for item in &binding.delegates {
                if let FInputBinding::Axis(axis) = &item.input
                    && item.function != "None"
                    && (!paused || item.paused)
                {
                    pending.push((item.function.clone(), Value::Float(input.axis(axis))))
                }
            }
            let block = binding.block;
            for (name, arg) in pending {
                self.process_event(id, &name, &[arg])
                    .map_err(|e| format!("Actor {id} binding {name}: {e}"))?;
                count += 1;
            }
            if block {
                events.clear();
                break;
            }
        }
        input.restore_events(events);
        Ok(count)
    }
}

/// Convert legacy floats and large-world doubles into reflected spatial pin values.
pub(super) fn spatial(tag: &FPropertyTag<'_>) -> Result<Value, String> {
    let kind = tag.types.get(1).ok_or("Missing vector kind")?;
    let dim = if kind == "Vector2D" { 2 } else { 3 };
    let mut v = [0.; 3];
    if tag.data.len() == dim * 8 {
        for (dst, row) in v.iter_mut().zip(tag.data.as_chunks::<8>().0) {
            *dst = f64::from_le_bytes(*row)
        }
    } else if tag.data.len() == dim * 4 {
        for (dst, row) in v.iter_mut().zip(tag.data.as_chunks::<4>().0) {
            *dst = f64::from(f32::from_le_bytes(*row))
        }
    } else {
        return Err(format!("Invalid {kind} size {}", tag.data.len()));
    }
    if !v.iter().all(|n| n.is_finite()) {
        return Err(format!("Non-finite {kind}"));
    }
    Ok(match kind.as_str() {
        "Vector2D" => Value::Vector2([v[0], v[1]]),
        "Rotator" => Value::Rotator(v),
        _ => Value::Vector(v),
    })
}
