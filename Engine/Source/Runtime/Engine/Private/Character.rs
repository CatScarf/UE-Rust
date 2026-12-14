use crate::pawn::APawn;
use core_uobject::frame::{ScriptObject, Value};

#[derive(Clone, Debug)]
pub struct ACharacter {
    pub pawn: APawn,
    pub use_controller_rotation_yaw: bool,
    pub yaw: f64,
    pub base_eye_height: f64,
    pub crouched_eye_height: Option<f64>,
    pub can_ever_crouch: bool,
    pub wants_to_crouch: bool,
    pub is_crouched: bool,
    pub jump_max_count: i32,
    pub jump_max_hold_time: f32,
    pub pressed_jump: bool,
    pub was_jumping: bool,
    pub jump_key_hold_time: f32,
    pub jump_force_time_remaining: f32,
    pub jump_current_count: i32,
    pub jump_current_count_pre_jump: i32,
    pub falling: bool,
}

impl Default for ACharacter {
    /// Initialize the native character defaults before applying the Blueprint CDO.
    fn default() -> Self {
        Self {
            pawn: APawn::default(),
            use_controller_rotation_yaw: true,
            yaw: 0.,
            base_eye_height: 64.,
            crouched_eye_height: None,
            can_ever_crouch: false,
            wants_to_crouch: false,
            is_crouched: false,
            jump_max_count: 1,
            jump_max_hold_time: 0.,
            pressed_jump: false,
            was_jumping: false,
            jump_key_hold_time: 0.,
            jump_force_time_remaining: 0.,
            jump_current_count: 0,
            jump_current_count_pre_jump: 0,
            falling: false,
        }
    }
}

impl ACharacter {
    /// Load pawn eye height and jump settings from the generated class.
    pub fn from_class(
        bytes: &[u8],
        package: &core_uobject::package::FPackage,
        owner: i32,
    ) -> Result<Self, String> {
        Self::default()
            .apply_defaults(bytes, package, owner)
            .map_err(|e| format!("Initialize character: {e}"))
    }

    /// Apply the next class defaults to the inherited pawn state.
    pub fn apply_defaults(
        self,
        bytes: &[u8],
        package: &core_uobject::package::FPackage,
        owner: i32,
    ) -> Result<Self, String> {
        let defaults = package
            .class_defaults(bytes, owner)
            .map_err(|e| format!("Read character defaults: {e}"))?;
        let mut character = self;
        if let Some(Value::Bool(enabled)) = defaults.get("bUseControllerRotationYaw") {
            character.use_controller_rotation_yaw = *enabled;
        }
        if let Some(Value::Int(count)) = defaults.get("JumpMaxCount") {
            character.jump_max_count = *count;
        }
        if let Some(Value::Float(hold)) = defaults.get("JumpMaxHoldTime") {
            character.jump_max_hold_time = *hold;
        }
        if let Some(Value::Float(height)) = defaults.get("CrouchedEyeHeight") {
            if !height.is_finite() {
                return Err(format!("Invalid crouched eye height for class {owner}"));
            }
            character.crouched_eye_height = Some(f64::from(*height));
        }
        if let Some(Value::Float(height)) = defaults.get("BaseEyeHeight") {
            character.base_eye_height = f64::from(*height);
        }
        if !character.base_eye_height.is_finite() || !character.jump_max_hold_time.is_finite() {
            return Err(format!("Invalid character defaults for class {owner}"));
        }
        Ok(character)
    }

    /// Resolve the camera offset using the active stance and any authored override.
    pub fn eye_height(&self, crouched_half_height: f64) -> f64 {
        if self.is_crouched {
            self.crouched_eye_height
                .unwrap_or(0.8 * crouched_half_height)
        } else {
            self.base_eye_height
        }
    }

    /// Request a stance transition on the next movement update.
    pub fn crouch(&mut self, enabled: bool) {
        self.wants_to_crouch = enabled && self.can_ever_crouch;
    }

    /// Reserve the first jump for takeoff when a walking character falls off a ledge.
    pub fn can_jump(&self) -> bool {
        if self.is_crouched {
            return false;
        }
        if self.was_jumping && self.jump_max_hold_time > 0. {
            self.pressed_jump
                && self.jump_key_hold_time < self.jump_max_hold_time
                && self.jump_current_count <= self.jump_max_count
        } else {
            let used = if self.falling {
                self.jump_current_count.max(1)
            } else {
                self.jump_current_count
            };
            used < self.jump_max_count
        }
    }

    /// Consume a press once and keep applying force while the same jump is held.
    pub fn check_jump_input(&mut self, dt: f32) -> bool {
        self.jump_current_count_pre_jump = self.jump_current_count;
        if !self.pressed_jump {
            self.was_jumping = false;
            self.jump_force_time_remaining = 0.;
            return false;
        }
        if self.falling && self.jump_current_count == 0 {
            self.jump_current_count = 1;
        }
        let jumping = self.can_jump();
        if jumping && !self.was_jumping {
            self.jump_current_count += 1;
            self.jump_force_time_remaining = self.jump_max_hold_time;
        }
        self.was_jumping = jumping;
        self.jump_key_hold_time += dt;
        self.pressed_jump = self.jump_key_hold_time < self.jump_max_hold_time;
        jumping
    }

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
    const OUTPUTS: &'static [(&'static str, &'static [usize])] = APawn::OUTPUTS;

    /// Inherit mutable arguments from pawn library bindings.
    fn reference_slots(&self, name: &str) -> &'static [usize] {
        self.pawn.reference_slots(name)
    }

    /// Bind character input and inherited pawn methods.
    fn invoke(&mut self, name: &str, args: &mut [Value]) -> Result<Value, String> {
        match (name, &mut *args) {
            ("CanCrouch", []) => Ok(Value::Bool(self.can_ever_crouch && !self.is_crouched)),
            ("IsCrouched", []) => Ok(Value::Bool(self.is_crouched)),
            ("Crouch" | "UnCrouch", [] | [Value::Bool(_)]) => {
                self.crouch(name == "Crouch");
                Ok(Value::Void)
            }
            ("CanJump", []) => Ok(Value::Bool(self.can_jump())),
            ("IsJumpProvidingForce", []) => Ok(Value::Bool(self.jump_force_time_remaining > 0.)),
            ("GetJumpMaxHoldTime", []) => Ok(Value::Float(self.jump_max_hold_time)),
            ("Jump", []) => {
                self.jump();
                Ok(Value::Void)
            }
            ("StopJumping", []) => {
                self.stop_jumping();
                Ok(Value::Void)
            }

            _ => self
                .pawn
                .invoke(name, args)
                .map_err(|e| format!("Inherited character method: {e}")),
        }
    }
}
