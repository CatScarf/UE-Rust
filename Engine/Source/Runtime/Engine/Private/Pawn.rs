use core_uobject::frame::{ScriptObject, Value};

#[path = "PlayerController.rs"]
pub mod controller;
pub use controller::APlayerController;

#[derive(Clone, Debug)]
pub struct APawn {
    pub forward: [f64; 3],
    pub right: [f64; 3],
    pub control_input_vector: [f64; 3],
    pub last_control_input_vector: [f64; 3],
    pub rotation_input: [f32; 3],
    pub control_rotation: [f64; 3],
    pub ignore_move_input: bool,
    pub ignore_look_input: bool,
    pub local_player: bool,
}

impl Default for APawn {
    /// Start with identity orientation and no controller.
    fn default() -> Self {
        Self {
            forward: [1., 0., 0.],
            right: [0., 1., 0.],
            control_input_vector: [0.; 3],
            last_control_input_vector: [0.; 3],
            rotation_input: [0.; 3],
            control_rotation: [0.; 3],
            ignore_move_input: false,
            ignore_look_input: false,
            local_player: false,
        }
    }
}

impl APawn {
    /// Accumulate scaled world-space movement until the movement component consumes it.
    pub fn add_movement_input(&mut self, direction: [f64; 3], scale: f32, force: bool) {
        if force || !self.ignore_move_input {
            for (v, d) in self.control_input_vector.iter_mut().zip(direction) {
                *v += d * f64::from(scale);
            }
        }
    }

    /// Advance the input history once per movement update.
    pub fn consume_movement_input_vector(&mut self) -> [f64; 3] {
        self.last_control_input_vector = std::mem::take(&mut self.control_input_vector);
        self.last_control_input_vector
    }
}

impl ScriptObject for APawn {
    const OUTPUTS: &'static [(&'static str, &'static [usize])] =
        crate::kismet_math::UKismetMathLibrary::OUTPUTS;
    /// Recognize mutable Kismet library arguments.
    fn reference_slots(&self, name: &str) -> &'static [usize] {
        crate::kismet_math::UKismetMathLibrary::references(name)
    }
    /// Route reflected native calls to the controlled pawn without invoking engine binaries.
    fn invoke(&mut self, name: &str, args: &mut [Value]) -> Result<Value, String> {
        if name.starts_with("Array_") {
            return crate::kismet_array::UKismetArrayLibrary::invoke(name, args)
                .map_err(|e| format!("Pawn library: {e}"));
        }
        if let Some(value) = crate::kismet_math::UKismetMathLibrary::invoke(name, args) {
            return Ok(value);
        }
        match (name, &*args) {
            ("GetPendingMovementInputVector", []) => Ok(Value::Vector(self.control_input_vector)),
            ("GetLastMovementInputVector", []) => Ok(Value::Vector(self.last_control_input_vector)),
            ("GetControlRotation", []) => Ok(Value::Rotator(self.control_rotation)),
            ("GetActorForwardVector", []) => Ok(Value::Vector(self.forward)),
            ("GetActorRightVector", []) => Ok(Value::Vector(self.right)),
            ("AddMovementInput", [Value::Vector(dir), Value::Float(scale), Value::Bool(force)]) => {
                self.add_movement_input(*dir, *scale, *force);
                Ok(Value::Void)
            }
            (
                "AddControllerPitchInput" | "AddControllerYawInput" | "AddControllerRollInput",
                [Value::Float(delta)],
            ) => {
                if self.local_player && !self.ignore_look_input {
                    let axis = match name {
                        "AddControllerPitchInput" => 0,
                        "AddControllerYawInput" => 1,
                        _ => 2,
                    };
                    self.rotation_input[axis] += delta;
                }
                Ok(Value::Void)
            }
            _ => Err(format!("Unsupported pawn call {name} with {args:?}")),
        }
    }
}
