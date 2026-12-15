use crate::dsp;
use crate::modulation_matrix::{FModulationMatrix, FPatchDestination};
use std::cell::RefCell;
use std::rc::Rc;

/// Wet and dry gain levels used by effect chains.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FWetDry {
    pub wet_level: f32,
    pub dry_level: f32,
}

impl Default for FWetDry {
    /// Create a fully wet effect.
    fn default() -> Self {
        Self {
            wet_level: 1.0,
            dry_level: 0.0,
        }
    }
}

impl FWetDry {
    /// Create wet and dry levels.
    pub fn new(wet_level: f32, dry_level: f32) -> Self {
        Self {
            wet_level,
            dry_level,
        }
    }
}

/// Gain and pan processor with optional modulation-matrix destinations.
#[derive(Clone)]
pub struct FAmp {
    voice_id: i32,
    left_gain: f32,
    right_gain: f32,
    target_left_gain: f32,
    target_right_gain: f32,
    target_delta_samples: i32,
    current_lerp_sample: i32,
    target_left_slope: f32,
    target_right_slope: f32,
    gain_min: f32,
    gain_max: f32,
    gain_control: f32,
    gain_velocity: f32,
    gain_mod: f32,
    gain_env: f32,
    pan: f32,
    pan_mod: f32,
    mod_matrix: Option<Rc<RefCell<FModulationMatrix>>>,
    gain_scale_dest: Option<FPatchDestination>,
    gain_env_dest: Option<FPatchDestination>,
    gain_pan_dest: Option<FPatchDestination>,
    b_changed: bool,
}

impl Default for FAmp {
    /// Create an amp with neutral gain and pan.
    fn default() -> Self {
        Self {
            voice_id: 0,
            left_gain: 0.0,
            right_gain: 0.0,
            target_left_gain: 0.0,
            target_right_gain: 0.0,
            target_delta_samples: 0,
            current_lerp_sample: 0,
            target_left_slope: 0.0,
            target_right_slope: 0.0,
            gain_min: 0.0,
            gain_max: 1.0,
            gain_control: 1.0,
            gain_velocity: 1.0,
            gain_mod: 1.0,
            gain_env: 1.0,
            pan: 0.0,
            pan_mod: 0.0,
            mod_matrix: None,
            gain_scale_dest: None,
            gain_env_dest: None,
            gain_pan_dest: None,
            b_changed: false,
        }
    }
}

impl FAmp {
    /// Create an amp with neutral gain and pan.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initialize the amp and optional modulation destinations.
    pub fn init(&mut self, voice_id: i32, mod_matrix: Option<Rc<RefCell<FModulationMatrix>>>) {
        self.voice_id = voice_id.max(0);
        self.target_delta_samples = 256;
        if let Some(matrix) = &mod_matrix {
            let voice = self.voice_id as usize;
            if let Ok(dest) = matrix.borrow_mut().create_patch_destination(voice, 1, 1.0) {
                self.gain_scale_dest = Some(dest);
            }
            if let Ok(dest) = matrix.borrow_mut().create_patch_destination(voice, 1, 1.0) {
                self.gain_env_dest = Some(dest);
            }
            if let Ok(dest) = matrix.borrow_mut().create_patch_destination(voice, 1, 1.0) {
                self.gain_pan_dest = Some(dest);
            }
        }
        self.mod_matrix = mod_matrix;
        self.b_changed = true;
    }

    /// Set the direct gain in decibels.
    pub fn set_gain_db(&mut self, gain_db: f32) {
        self.gain_control = dsp::convert_to_linear(gain_db);
        self.b_changed = true;
    }

    /// Set the gain modulation in decibels.
    pub fn set_gain_mod_db(&mut self, gain_mod_db: f32) {
        let linear = dsp::convert_to_linear(gain_mod_db);
        self.gain_mod = dsp::get_unipolar(linear);
        self.b_changed = true;
    }

    /// Set the direct linear gain.
    pub fn set_gain(&mut self, gain_linear: f32) {
        self.gain_control = gain_linear;
        self.b_changed = true;
    }

    /// Set a bipolar linear gain modulation.
    pub fn set_gain_mod(&mut self, bipolar_gain_mod_linear: f32) {
        self.gain_mod = dsp::get_unipolar(bipolar_gain_mod_linear);
        self.b_changed = true;
    }

    /// Set the envelope gain.
    pub fn set_gain_env(&mut self, gain_env: f32) {
        self.gain_env = gain_env;
        self.b_changed = true;
    }

    /// Set the envelope gain in decibels.
    pub fn set_gain_env_db(&mut self, gain_env_db: f32) {
        self.gain_env = dsp::convert_to_linear(gain_env_db);
    }

    /// Set the allowed output gain range.
    pub fn set_gain_range(&mut self, minimum: f32, maximum: f32) {
        self.gain_min = minimum;
        self.gain_max = maximum;
        self.b_changed = true;
    }

    /// Set the MIDI velocity used for gain scaling.
    pub fn set_velocity(&mut self, velocity: f32) {
        self.gain_velocity = dsp::get_gain_from_velocity(velocity);
        self.b_changed = true;
    }

    /// Set the linear pan value.
    pub fn set_pan(&mut self, pan: f32) {
        self.pan = pan;
        self.b_changed = true;
    }

    /// Set the pan modulator.
    pub fn set_pan_modulator(&mut self, pan_mod: f32) {
        self.pan_mod = pan_mod;
        self.b_changed = true;
    }

    /// Poll modulation destinations and recompute target gains.
    pub fn update(&mut self) {
        if let Some(matrix) = &self.mod_matrix {
            let matrix = matrix.borrow();
            let voice = self.voice_id as usize;
            if let Some(dest) = &self.gain_scale_dest
                && let Some(value) = matrix.get_destination_value(voice, dest)
            {
                self.gain_mod = value;
                self.b_changed = true;
            }
            if let Some(dest) = &self.gain_env_dest
                && let Some(value) = matrix.get_destination_value(voice, dest)
            {
                self.gain_env = value;
                self.b_changed = true;
            }
            if let Some(dest) = &self.gain_pan_dest
                && let Some(value) = matrix.get_destination_value(voice, dest)
            {
                self.pan_mod = value;
                self.b_changed = true;
            }
        }
        if !self.b_changed {
            return;
        }
        self.b_changed = false;
        let pan_sum = (self.pan + self.pan_mod).clamp(-1.0, 1.0);
        let (pan_left, pan_right) = dsp::get_stereo_pan(pan_sum);
        let gain_product = (self.gain_control * self.gain_mod * self.gain_velocity * self.gain_env)
            .clamp(self.gain_min, self.gain_max);
        self.target_left_gain = gain_product * pan_left;
        self.target_right_gain = gain_product * pan_right;
        self.current_lerp_sample = 0;
        self.target_left_slope =
            (self.target_left_gain - self.left_gain) / self.target_delta_samples.max(1) as f32;
        self.target_right_slope =
            (self.target_right_gain - self.right_gain) / self.target_delta_samples.max(1) as f32;
    }

    /// Advance the gain ramp and multiply pre-supplied output gains.
    pub fn generate(&mut self, out_gain_left: &mut f32, out_gain_right: &mut f32) {
        self.advance_ramp();
        *out_gain_left *= self.left_gain;
        *out_gain_right *= self.right_gain;
    }

    /// Process one mono input sample into stereo.
    pub fn process_audio_mono(&mut self, left_in: f32) -> (f32, f32) {
        self.advance_ramp();
        (left_in * self.left_gain, left_in * self.right_gain)
    }

    /// Process one stereo input sample into stereo.
    pub fn process_audio_stereo(&mut self, left_in: f32, right_in: f32) -> (f32, f32) {
        self.advance_ramp();
        (left_in * self.left_gain, right_in * self.right_gain)
    }

    /// Reset the modulation and envelope gain state.
    pub fn reset(&mut self) {
        self.gain_env = 1.0;
        self.gain_mod = 1.0;
    }

    /// Advance the current gain interpolation by one sample.
    fn advance_ramp(&mut self) {
        if self.current_lerp_sample < self.target_delta_samples {
            self.left_gain += self.target_left_slope;
            self.right_gain += self.target_right_slope;
            self.current_lerp_sample += 1;
        }
    }
}
