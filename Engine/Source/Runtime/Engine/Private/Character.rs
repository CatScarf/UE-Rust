use crate::pawn::APawn;
use core_uobject::frame::{ScriptObject, Value};

#[derive(Debug, Default)]
pub struct ACharacter {
    pub pawn: APawn,
    pub pressed_jump: bool,
    pub was_jumping: bool,
    pub jump_key_hold_time: f32,
    pub jump_force_time_remaining: f32,
    pub jump_current_count: i32,
    pub jump_current_count_pre_jump: i32,
    pub falling: bool,
}

impl ACharacter {
    /// Latch the jump key until movement consumes the request.
    pub fn jump(&mut self) {
        self.pressed_jump = true;
        self.jump_key_hold_time = 0.;
    }

    /// Cancel held jump force while preserving the midair jump count.
    pub fn stop_jumping(&mut self) {
        self.pressed_jump = false;
        self.was_jumping = false;
        self.jump_key_hold_time = 0.;
        self.jump_force_time_remaining = 0.;
        if !self.falling {
            self.jump_current_count = 0;
            self.jump_current_count_pre_jump = 0;
        }
    }
}

impl ScriptObject for ACharacter {
    const OUTPUTS: &'static [(&'static str, &'static [usize])] = &[("BreakVector2D", &[1, 2])];

    /// Bind character input, inherited pawn methods and the input graph's value conversions.
    fn invoke(&mut self, name: &str, args: &mut [Value]) -> Result<Value, String> {
        match (name, &mut *args) {
            ("Jump", []) => {
                self.jump();
                Ok(Value::Void)
            }
            ("StopJumping", []) => {
                self.stop_jumping();
                Ok(Value::Void)
            }
            ("BreakVector2D", [Value::Vector2(v), x, y]) => {
                *x = Value::Double(v[0]);
                *y = Value::Double(v[1]);
                Ok(Value::Void)
            }
            ("Conv_InputActionValueToBool", [Value::InputAction(v)]) => Ok(Value::Bool(
                v.iter().map(|n| n * n).sum::<f64>() >= f64::from(1e-4_f32 * 1e-4_f32),
            )),
            ("Conv_InputActionValueToAxis1D", [Value::InputAction(v)]) => Ok(Value::Double(v[0])),
            ("Conv_InputActionValueToAxis2D", [Value::InputAction(v)]) => {
                Ok(Value::Vector2([v[0], v[1]]))
            }
            ("Conv_InputActionValueToAxis3D", [Value::InputAction(v)]) => Ok(Value::Vector(*v)),
            _ => self
                .pawn
                .invoke(name, args)
                .map_err(|e| format!("Inherited character method: {e}")),
        }
    }
}
