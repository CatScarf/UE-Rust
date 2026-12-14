use crate::{ETriggerEvent, FInputActionInstance, UEnhancedInputComponent, UInputMappingContext};
use core_uobject::frame::ScriptObject;

#[derive(Default, Clone)]
struct ActionState {
    value: [f64; 3],
    previous: crate::ETriggerState,
    current: crate::ETriggerState,
    triggered: f32,
    elapsed: f32,
}

pub struct UEnhancedPlayerInput {
    context: UInputMappingContext,
    keys: Vec<[f64; 3]>,
    states: Vec<ActionState>,
    held: std::collections::BTreeMap<String, [f64; 3]>,
    mouse: [f64; 2],
    wheel: f64,
}

impl UEnhancedPlayerInput {
    /// Allocate persistent key and action state once per context.
    pub fn new(context: UInputMappingContext) -> Self {
        Self {
            keys: vec![[0.; 3]; context.mappings.len()],
            states: vec![ActionState::default(); context.actions.len()],
            context,
            held: Default::default(),
            mouse: [0.; 2],
            wheel: 0.,
        }
    }

    /// Transfer held input and surviving action clocks across a context rebuild.
    pub fn rebuild_control_mappings(&mut self, context: UInputMappingContext) {
        let mut rebuilt = Self::new(context);
        for (action, state) in rebuilt.context.actions.iter().zip(&mut rebuilt.states) {
            if let Some(i) = self
                .context
                .actions
                .iter()
                .position(|a| a.package == action.package && a.name == action.name)
            {
                *state = std::mem::take(&mut self.states[i]);
            }
        }
        rebuilt.held = std::mem::take(&mut self.held);
        for (mapping, key) in rebuilt.context.mappings.iter().zip(&mut rebuilt.keys) {
            if let Some(value) = rebuilt.held.get(&mapping.key.to_ascii_lowercase()) {
                *key = *value
            }
        }
        if self.mouse != [0.; 2] {
            rebuilt.mouse_delta("Mouse2D", [self.mouse[0], self.mouse[1], 0.]);
        }
        if self.wheel != 0. {
            rebuilt.input_key("MouseWheelAxis", [self.wheel, 0., 0.]);
        }
        *self = rebuilt;
    }

    /// Release held keys when the owning game viewport loses focus.
    pub fn flush_pressed_keys(&mut self) {
        self.keys.fill([0.; 3]);
        self.held.clear();
        self.mouse = [0.; 2];
        self.wheel = 0.;
    }

    /// Accumulate raw mouse axes and their paired vector until the next input tick.
    fn mouse_delta(&mut self, key: &str, value: [f64; 3]) -> bool {
        let (x, y) = match key {
            "MouseX" => (value[0], 0.),
            "MouseY" => (0., value[0]),
            _ => (value[0], value[1]),
        };
        self.mouse[0] += x;
        self.mouse[1] += y;
        let mut mapped = false;
        for (mapping, v) in self.context.mappings.iter().zip(&mut self.keys) {
            match mapping.key.as_str() {
                "MouseX" if key != "MouseY" => v[0] += x,
                "MouseY" if key != "MouseX" => v[0] += y,
                "Mouse2D" => {
                    v[0] += x;
                    v[1] += y;
                }
                _ => continue,
            }
            mapped = true;
        }
        mapped
    }

    /// Update every mapping bound to this physical key.
    pub fn input_key(&mut self, key: &str, value: [f64; 3]) -> bool {
        if let Some(axis) = ["MouseX", "MouseY", "Mouse2D"]
            .into_iter()
            .find(|axis| axis.eq_ignore_ascii_case(key))
        {
            return self.mouse_delta(axis, value);
        }
        if key.eq_ignore_ascii_case("MouseWheelAxis") {
            self.wheel += value[0];
        } else if value == [0.; 3] {
            self.held.remove(&key.to_ascii_lowercase());
        } else {
            self.held.insert(key.to_ascii_lowercase(), value);
        }
        let mut mapped = false;
        for (mapping, v) in self.context.mappings.iter().zip(&mut self.keys) {
            if key.eq_ignore_ascii_case("MouseWheelAxis")
                && ((value[0] > 0. && mapping.key.eq_ignore_ascii_case("MouseScrollUp"))
                    || (value[0] < 0. && mapping.key.eq_ignore_ascii_case("MouseScrollDown")))
            {
                v[0] = 1.;
                mapped = true;
            } else if mapping.key.eq_ignore_ascii_case(key) {
                if key.eq_ignore_ascii_case("MouseWheelAxis") {
                    v[0] += value[0];
                } else {
                    *v = value;
                }
                mapped = true;
            }
        }
        mapped
    }

    /// Merge held keys, evaluate action modifiers and fire trigger transitions.
    pub fn tick(
        &mut self,
        dt: f32,
        component: &mut UEnhancedInputComponent<'_>,
        receiver: &mut impl ScriptObject,
    ) -> Result<usize, String> {
        let resumed = component
            .tick_latent(receiver, dt)
            .map_err(|e| format!("Deferred action tick: {e}"))?;
        self.evaluate(dt, |action, instance| {
            component.dispatch(receiver, action, instance)
        })
        .map(|count| count + resumed)
        .map_err(|e| format!("Dispatch inputs: {e}"))
    }

    /// Advance the persistent input state for one frame and emit ordered action events.
    pub fn evaluate(
        &mut self,
        dt: f32,
        mut dispatch: impl FnMut(&str, FInputActionInstance) -> Result<usize, String>,
    ) -> Result<usize, String> {
        if !dt.is_finite() || dt < 0. {
            return Err(format!("Invalid input delta {dt}"));
        }
        use crate::{ETriggerState as State, UInputTrigger};
        self.mouse = [0.; 2];
        self.wheel = 0.;
        for state in &mut self.states {
            state.value = [0.; 3];
            state.current = State::None
        }
        for (mapping, key) in self.context.mappings.iter_mut().zip(&mut self.keys) {
            let action = &self.context.actions[mapping.action];
            let mut value = if matches!(
                mapping.key.as_str(),
                "Mouse2D"
                    | "MouseX"
                    | "MouseY"
                    | "MouseWheelAxis"
                    | "MouseScrollUp"
                    | "MouseScrollDown"
            ) {
                std::mem::take(key)
            } else {
                *key
            };
            value[action.dimensions.max(1)..].fill(0.);
            for modifier in &mapping.modifiers {
                value = modifier.modify_raw(value, action.dimensions)
            }
            let state = &mut self.states[mapping.action];
            let fallback = if value.iter().any(|v| *v != 0.) {
                State::Triggered
            } else {
                State::None
            };
            state.current = state.current.max(UInputTrigger::evaluate(
                &mut mapping.triggers,
                value,
                fallback,
            ));
            for (dst, src) in state.value.iter_mut().zip(value) {
                if action.cumulative {
                    *dst += src
                } else if src.abs() >= dst.abs() {
                    *dst = src
                }
            }
        }
        let mut count = 0;
        for (action, state) in self.context.actions.iter_mut().zip(&mut self.states) {
            for modifier in &action.modifiers {
                state.value = modifier.modify_raw(state.value, action.dimensions)
            }
            let current = UInputTrigger::evaluate(&mut action.triggers, state.value, state.current);
            let previous = std::mem::replace(&mut state.previous, current);
            let event = match (previous, current) {
                (State::None, State::None) => continue,
                (State::Ongoing, State::None) => ETriggerEvent::Canceled,
                (State::Triggered, State::None) => ETriggerEvent::Completed,
                (State::None, State::Ongoing) => ETriggerEvent::Started,
                (_, State::Ongoing) => ETriggerEvent::Ongoing,
                (_, State::Triggered) => ETriggerEvent::Triggered,
            };
            if current != State::None {
                state.elapsed += dt
            }
            if current == State::Triggered {
                state.triggered += dt
            }
            let value = state.value;
            let mut send = |event| {
                dispatch(
                    &action.name,
                    FInputActionInstance {
                        event,
                        value,
                        elapsed: state.elapsed,
                        triggered: state.triggered,
                    },
                )
            };
            if current == State::Triggered && previous == State::None {
                count += send(ETriggerEvent::Started)
                    .map_err(|e| format!("Start {}: {e}", action.name))?;
            }
            count += send(event).map_err(|e| format!("Evaluate {}: {e}", action.name))?;
            if current == State::None {
                state.elapsed = 0.
            }
            if current != State::Triggered {
                state.triggered = 0.
            }
        }
        Ok(count)
    }
}
