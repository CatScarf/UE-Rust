use crate::{
    FBlueprintEnhancedInputActionBinding, UEnhancedInputActionDelegateBinding,
    UEnhancedPlayerInput, UInputMappingContext,
};
use core_uobject::frame::Value;
use std::collections::{BTreeMap, BTreeSet};
use ue_engine::blueprint_generated_class::FLevelScriptRuntime;

pub struct FEnhancedActorInput {
    player: UEnhancedPlayerInput,
    contexts: Vec<(String, i32)>,
    delegates: BTreeMap<i32, Vec<FBlueprintEnhancedInputActionBinding>>,
    held: BTreeSet<String>,
    injecting: bool,
}

impl Default for FEnhancedActorInput {
    /// Begin with no mappings until a player or level graph enables one.
    fn default() -> Self {
        Self {
            player: UEnhancedPlayerInput::new(Default::default()),
            contexts: Vec::new(),
            delegates: BTreeMap::new(),
            held: BTreeSet::new(),
            injecting: false,
        }
    }
}

impl FEnhancedActorInput {
    /// Link the input delegate subobjects on every class layer of a placed receiver.
    fn link(
        level: &FLevelScriptRuntime<'_>,
        id: i32,
    ) -> Result<Vec<FBlueprintEnhancedInputActionBinding>, String> {
        let mut result = Vec::new();
        for layer in level.input_layers(id).ok_or("Unbound input receiver")? {
            let groups = UEnhancedInputActionDelegateBinding::load(&layer.bytes, &layer.package)
                .map_err(|e| format!("Delegate class {}: {e}", layer.package_name))?;
            result.extend(
                groups
                    .into_iter()
                    .filter(|g| g.owner == layer.owner)
                    .flat_map(|g| g.bindings),
            );
        }
        Ok(result)
    }

    /// Resolve mapping edits once, retaining action history through priority changes.
    fn synchronize(&mut self, level: &FLevelScriptRuntime<'_>) -> Result<(), String> {
        if level.mapping_contexts() != self.contexts {
            let mut next = level.mapping_contexts().to_vec();
            let context = UInputMappingContext::merge(level.input_content, &mut next)
                .map_err(|e| format!("Actor mappings: {e}"))?;
            self.player.rebuild_control_mappings(context);
            self.contexts = level.mapping_contexts().to_vec();
        }
        Ok(())
    }

    /// Forward physical transitions even if a legacy binding consumes the corresponding edge.
    fn sample(&mut self, input: &ue_engine::player_input::UPlayerInput) {
        self.held.retain(|key| {
            if input.held_keys().any(|v| key == v) {
                true
            } else {
                self.player.input_key(key, [0.; 3]);
                false
            }
        });
        for key in input.held_keys() {
            if !self.held.contains(key) {
                self.held.insert(key.into());
                self.player.input_key(key, [1., 0., 0.]);
            }
        }
        let [x, y] = input.mouse_axes();
        if x != 0. || y != 0. {
            self.player.input_key("Mouse2D", [x.into(), y.into(), 0.]);
        }
    }

    /// Deliver enhanced action callbacks to the same persistent frame used by BeginPlay.
    pub fn tick(
        &mut self,
        world: &ue_engine::UWorld,
        level: &mut FLevelScriptRuntime<'_>,
        input: &ue_engine::player_input::UPlayerInput,
        dt: f32,
    ) -> Result<usize, String> {
        self.synchronize(level)
            .map_err(|e| format!("Refresh input: {e}"))?;
        let injections = level.take_input_injections();
        let previous = std::mem::replace(&mut self.injecting, !injections.is_empty());
        if !previous && self.contexts.is_empty() && injections.is_empty() {
            self.held.clear();
            self.player.flush_pressed_keys();
            return Ok(0);
        }
        self.sample(input);
        for (name, value) in injections {
            self.player
                .ensure_injected_action(level.input_content, &name)
                .map_err(|e| format!("Resolve injection: {e}"))?;
            self.player
                .inject_input_for_action(&name, value)
                .map_err(|e| format!("Actor injection: {e}"))?;
        }
        let receivers = level.input_receivers();
        for &id in &receivers {
            if let std::collections::btree_map::Entry::Vacant(entry) = self.delegates.entry(id) {
                entry.insert(Self::link(level, id).map_err(|e| format!("Bind actor {id}: {e}"))?);
            }
        }
        self.player
            .evaluate(dt, |action, instance| {
                let mut count = 0;
                for &id in &receivers {
                    let bindings = self
                        .delegates
                        .get(&id)
                        .ok_or("Missing linked input receiver")?;
                    for binding in bindings {
                        if binding.trigger_event != instance.event
                            || !binding.action_name.eq_ignore_ascii_case(action)
                        {
                            continue;
                        }
                        let mut pins = [
                            Value::InputAction(instance.value),
                            Value::Float(instance.elapsed),
                            Value::Float(instance.triggered),
                            Value::Object(binding.input_action),
                        ];
                        level
                            .process_world_event(
                                Some(world),
                                id,
                                &binding.function_name_to_bind,
                                &mut pins,
                            )
                            .map_err(|e| format!("Actor {id} action {action}: {e}"))?;
                        count += 1;
                    }
                }
                Ok(count)
            })
            .map_err(|e| format!("Actor input actions: {e}"))
    }
}
