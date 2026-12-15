/// Linear interpolation state for a continuously updated audio parameter.
#[derive(Clone, Debug)]
pub struct FParam {
    current_value: f32,
    #[allow(dead_code)]
    starting_value: f32,
    target_value: f32,
    delta_value: f32,
    b_is_init: bool,
}

impl Default for FParam {
    /// Create an initialized parameter at zero.
    fn default() -> Self {
        Self::new()
    }
}

impl FParam {
    /// Create an initialized parameter at zero.
    pub fn new() -> Self {
        Self {
            current_value: 0.0,
            starting_value: 0.0,
            target_value: 0.0,
            delta_value: 0.0,
            b_is_init: true,
        }
    }

    /// Set a new target value reached over the requested number of frames.
    pub fn set_value(&mut self, in_value: f32, in_num_interp_frames: i32) {
        self.target_value = in_value;
        if self.b_is_init || in_num_interp_frames == 0 {
            self.b_is_init = false;
            self.starting_value = self.target_value;
            self.current_value = self.target_value;
            self.delta_value = 0.0;
        } else {
            self.delta_value = (in_value - self.current_value) / in_num_interp_frames as f32;
            self.starting_value = self.current_value;
        }
    }

    /// Mark the parameter for initialization on its next value change.
    pub fn init(&mut self) {
        self.b_is_init = true;
    }

    /// Snap the current value to the target and clear the interpolation delta.
    pub fn reset(&mut self) {
        self.delta_value = 0.0;
        self.current_value = self.target_value;
    }

    /// Advance one frame and return the current value.
    pub fn update(&mut self) -> f32 {
        self.current_value += self.delta_value;
        self.current_value
    }

    /// Return the current value without advancing.
    pub fn get_value(&self) -> f32 {
        self.current_value
    }

    /// Return the target value.
    pub fn get_target(&self) -> f32 {
        self.target_value
    }
}
