use crate::{
    input_delegate_binding::EInputEvent,
    input_settings::{FInputChord, UInputSettings},
};
use std::collections::BTreeMap;

#[derive(Default)]
struct FMouseSample {
    last: f32,
    idle: f32,
}

impl FMouseSample {
    /// Reconstruct short gaps and smooth consecutive high-frequency samples.
    fn update(&mut self, mut delta: f32, dt: f32, interval: f32, count: u32) -> f32 {
        if delta == 0. {
            self.idle += dt;
            if self.idle < interval {
                return self.last * dt / interval;
            }
            self.last = 0.;
            return 0.;
        }
        self.idle = 0.;
        let mut samples = count.max(1) as f32;
        if self.last != 0. {
            if dt < interval * (samples + 1.) {
                delta *= dt / (interval * samples)
            } else {
                samples = (dt / interval).floor().max(1.)
            }
        }
        self.last = delta / samples;
        delta
    }
}

pub struct UPlayerInput {
    pub settings: UInputSettings,
    held: BTreeMap<String, FInputChord>,
    edges: Vec<(FInputChord, EInputEvent)>,
    axes: BTreeMap<String, f32>,
    mouse: [f32; 2],
    history: [FMouseSample; 2],
    samples: u32,
    total_time: f32,
    total_samples: u64,
    values: BTreeMap<String, f32>,
}

impl UPlayerInput {
    /// Initialize the sampling estimator independently for each local player.
    pub fn new(settings: UInputSettings) -> Self {
        Self {
            settings,
            held: BTreeMap::new(),
            edges: Vec::new(),
            axes: BTreeMap::new(),
            mouse: [0.; 2],
            history: Default::default(),
            samples: 0,
            total_time: 0.0083,
            total_samples: 1,
            values: BTreeMap::new(),
        }
    }

    /// Expose the physical key state before actor or pawn bindings consume the input.
    pub fn held_keys(&self) -> impl Iterator<Item = &str> {
        self.held.keys().map(String::as_str)
    }

    /// Record the modifier state at the time of the event rather than at dispatch.
    pub fn input_key(&mut self, key: &str, down: bool) {
        if !down {
            if let Some(chord) = self.held.remove(key) {
                self.edges.push((chord, EInputEvent::Released));
            }
            return;
        }
        if let Some(pressed) = self.held.get(key) {
            self.edges.push((pressed.clone(), EInputEvent::Repeat));
            return;
        }
        let held = |left: &str, right: &str| {
            key == left
                || key == right
                || self.held.contains_key(left)
                || self.held.contains_key(right)
        };
        let chord = FInputChord {
            key: key.into(),
            shift: held("LeftShift", "RightShift"),
            ctrl: held("LeftControl", "RightControl"),
            alt: held("LeftAlt", "RightAlt"),
            cmd: held("LeftCommand", "RightCommand"),
        };
        self.held.insert(key.into(), chord.clone());
        self.edges.push((chord, EInputEvent::Pressed));
    }

    /// Accumulate all relative packets delivered before the next input tick.
    pub fn mouse_delta(&mut self, x: f32, y: f32) {
        self.mouse[0] += x;
        self.mouse[1] += y;
        self.samples = self.samples.saturating_add(1);
    }

    /// Store a persistent analog axis until its next hardware sample.
    pub fn input_axis(&mut self, key: &str, value: f32) {
        self.axes.insert(key.into(), value);
    }

    /// Simulate key releases before clearing transient input on loss of focus.
    pub fn flush_pressed_keys(&mut self) {
        for chord in std::mem::take(&mut self.held).into_values() {
            self.edges.push((chord, EInputEvent::Released));
        }
        self.axes.clear();
        self.mouse = [0.; 2];
        self.samples = 0;
        self.clear_smoothing();
        self.values.clear();
    }

    /// Reset the native mouse estimator after pauses and slow frames.
    fn clear_smoothing(&mut self) {
        self.history = Default::default();
        self.total_time = 0.0083;
        self.total_samples = 1;
    }

    /// Resolve an analog sample against configured axis properties.
    fn massage(&self, key: &str, value: f32) -> f32 {
        self.settings
            .properties
            .get(key)
            .map_or(value, |properties| properties.massage(value))
    }

    /// Evaluate axis sums once per frame, including zero-valued releases.
    pub fn process_input(&mut self, dt: f32, fov: f32) -> Result<(), String> {
        if !dt.is_finite() || dt < 0. || !fov.is_finite() || fov <= 0. {
            return Err(format!("Invalid input timing {dt} or FOV {fov}"));
        }
        let smooth = self.settings.smooth_mouse && dt < 0.25;
        if !smooth {
            self.clear_smoothing()
        }
        let count = std::mem::take(&mut self.samples);
        let mouse = std::mem::take(&mut self.mouse);
        let interval = self.total_time / self.total_samples as f32;
        for (index, key) in ["MouseX", "MouseY"].into_iter().enumerate() {
            let mut value = self.massage(key, mouse[index]);
            if let Some(scale) = self.settings.fov_scale {
                value *= scale * fov
            }
            if smooth {
                value = self.history[index].update(value, dt, interval, count)
            }
            self.axes.insert(key.into(), value);
        }
        if smooth && count > 0 && mouse[0] != 0. && dt > 0. {
            self.total_samples += u64::from(count);
            self.total_time += dt;
        }
        for (axis, mappings) in &self.settings.axes {
            let mut value = 0.;
            for (key, scale) in mappings {
                let sample = match self.axes.get(key) {
                    Some(raw) if matches!(key.as_str(), "MouseX" | "MouseY") => *raw,
                    Some(raw) => self.massage(key, *raw),
                    None => f32::from(u8::from(self.held.contains_key(key))),
                };
                value += sample * scale;
            }
            if !value.is_finite() {
                return Err(format!("Invalid axis {axis}"));
            }
            if let Some(previous) = self.values.get_mut(axis) {
                *previous = value
            } else {
                self.values.insert(axis.clone(), value);
            }
        }
        self.axes.remove("MouseWheelAxis");
        Ok(())
    }

    /// Route the digital scroll edge pair before the continuous wheel axis.
    pub fn input_wheel(&mut self, steps: f32) {
        if steps == 0. || !steps.is_finite() {
            return;
        }
        let key = if steps < 0. {
            "MouseScrollDown"
        } else {
            "MouseScrollUp"
        };
        self.input_key(key, true);
        self.input_key(key, false);
        self.input_axis("MouseWheelAxis", steps);
    }

    /// Read processed mouse key states independently of the pawn's named actions.
    pub fn mouse_axes(&self) -> [f32; 2] {
        ["MouseX", "MouseY"].map(|key| self.axes.get(key).copied().unwrap_or_default())
    }

    /// Discard unhandled digital edges after the last input component has run.
    pub fn finish_frame(&mut self) {
        self.edges.clear()
    }

    /// Return unconsumed edges to lower-priority components in their original order.
    pub(crate) fn restore_events(&mut self, events: Vec<(FInputChord, EInputEvent)>) {
        self.edges = events;
    }

    /// Return the current mapped value, including zero for unmapped axes.
    pub fn axis(&self, name: &str) -> f32 {
        self.values.get(name).copied().unwrap_or(0.)
    }

    /// Consume queued edges in hardware delivery order.
    pub(crate) fn take_events(&mut self) -> Vec<(FInputChord, EInputEvent)> {
        std::mem::take(&mut self.edges)
    }
}
