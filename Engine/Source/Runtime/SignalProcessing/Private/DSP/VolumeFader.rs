use crate::dsp;
use std::f32::consts::{FRAC_PI_2, PI};

const SMALL_NUMBER: f32 = 1.0e-8;
const KINDA_SMALL_NUMBER: f32 = 1.0e-4;

/// Fade shape used by the volume fader.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EFaderCurve {
    #[default]
    Linear,
    Logarithmic,
    SCurve,
    Sin,
    Count,
}

/// Control-rate volume fader with optional duration and curves.
#[derive(Clone, Debug)]
pub struct FVolumeFader {
    alpha: f32,
    target: f32,
    active_duration: f32,
    fade_duration: f32,
    elapsed: f32,
    fade_curve: EFaderCurve,
    starting_value: f32,
}

impl Default for FVolumeFader {
    /// Create a unity fader.
    fn default() -> Self {
        Self {
            alpha: 1.0,
            target: 1.0,
            active_duration: -1.0,
            fade_duration: -1.0,
            elapsed: 0.0,
            fade_curve: EFaderCurve::Linear,
            starting_value: 1.0,
        }
    }
}

impl FVolumeFader {
    /// Create a unity fader.
    pub fn new() -> Self {
        Self::default()
    }

    /// Activate the fader if it was deactivated.
    pub fn activate(&mut self) {
        if self.active_duration == 0.0 {
            self.active_duration = -1.0;
        }
    }

    /// Deactivate the fader and stop any fade.
    pub fn deactivate(&mut self) {
        self.stop_fade();
        self.active_duration = 0.0;
    }

    /// Return the configured active duration.
    pub fn get_active_duration(&self) -> f32 {
        self.active_duration
    }

    /// Return the current fader output volume.
    pub fn get_volume(&self) -> f32 {
        Self::alpha_to_volume(
            self.alpha,
            self.fade_curve,
            self.starting_value,
            self.target,
        )
    }

    /// Return the volume after a future time delta without mutating state.
    pub fn get_volume_after_time(&self, delta_time: f32) -> f32 {
        let delta_time = delta_time.max(0.0);
        let mut future_alpha = self.alpha;
        let duration = self.elapsed + delta_time;
        if self.active_duration >= 0.0 && duration > self.active_duration {
            return 1.0;
        }
        if duration < self.fade_duration {
            let (min_value, max_value) = if self.alpha < self.target {
                (self.alpha, self.target)
            } else {
                (self.target, self.alpha)
            };
            future_alpha = self.alpha
                + (self.target - self.alpha) * delta_time / (self.fade_duration - self.elapsed);
            future_alpha = future_alpha.clamp(min_value, max_value);
        }
        Self::alpha_to_volume(
            future_alpha,
            self.fade_curve,
            self.starting_value,
            self.target,
        )
    }

    /// Return the configured fade duration.
    pub fn get_fade_duration(&self) -> f32 {
        self.fade_duration
    }

    /// Return the configured fade curve.
    pub fn get_curve(&self) -> EFaderCurve {
        self.fade_curve
    }

    /// Return the target volume in output units.
    pub fn get_target_volume(&self) -> f32 {
        match self.fade_curve {
            EFaderCurve::Linear | EFaderCurve::SCurve | EFaderCurve::Sin => self.target,
            EFaderCurve::Logarithmic => dsp::convert_to_linear(self.target),
            EFaderCurve::Count => 1.0,
        }
    }

    /// Return whether the fader is active.
    pub fn is_active(&self) -> bool {
        self.elapsed < self.active_duration || self.active_duration < 0.0
    }

    /// Return whether the fader is currently fading.
    pub fn is_fading(&self) -> bool {
        self.elapsed < self.fade_duration
    }

    /// Return whether the fader is fading toward a higher value.
    pub fn is_fading_in(&self) -> bool {
        self.is_fading() && self.target > self.alpha
    }

    /// Return whether the fader is fading toward a lower value.
    pub fn is_fading_out(&self) -> bool {
        self.is_fading() && self.target < self.alpha
    }

    /// Set the active duration in seconds.
    pub fn set_active_duration(&mut self, duration: f32) {
        if duration < 0.0 {
            self.activate();
        } else {
            self.active_duration = duration;
            self.elapsed = 0.0;
        }
    }

    /// Set the volume immediately and cancel any fade.
    pub fn set_volume(&mut self, volume: f32) {
        self.alpha = volume;
        self.elapsed = 0.0;
        self.fade_curve = EFaderCurve::Linear;
        self.fade_duration = -1.0;
        self.target = volume;
    }

    /// Start a fade toward a target volume over a duration.
    pub fn start_fade(&mut self, volume: f32, duration: f32, curve: EFaderCurve) {
        if duration <= 0.0 {
            self.set_volume(volume);
            return;
        }
        if curve != EFaderCurve::Logarithmic {
            if self.fade_curve == EFaderCurve::Logarithmic {
                self.alpha = dsp::convert_to_linear(self.alpha);
            }
            self.target = volume;
        } else {
            if self.fade_curve != EFaderCurve::Logarithmic {
                self.alpha = dsp::convert_to_decibels_with_floor(self.alpha, KINDA_SMALL_NUMBER);
            }
            self.target = dsp::convert_to_decibels_with_floor(volume, KINDA_SMALL_NUMBER);
        }
        self.elapsed = 0.0;
        self.fade_curve = curve;
        self.fade_duration = duration;
        self.starting_value = self.alpha;
    }

    /// Stop the current fade at the current value.
    pub fn stop_fade(&mut self) {
        if self.fade_curve == EFaderCurve::Logarithmic {
            self.alpha = dsp::convert_to_linear(self.alpha);
        }
        self.target = self.alpha;
        self.fade_curve = EFaderCurve::Linear;
        self.elapsed = self.active_duration;
        self.fade_duration = -1.0;
    }

    /// Advance the fader by a delta time in seconds.
    pub fn update(&mut self, delta_time: f32) {
        let was_fading = self.is_fading();
        let was_active = self.is_active();
        self.elapsed += delta_time;
        if !was_fading || !was_active {
            return;
        }
        if self.fade_duration < self.elapsed {
            self.alpha = self.target;
            self.stop_fade();
            return;
        }
        let (min_value, max_value) = if self.alpha < self.target {
            (self.alpha, self.target)
        } else {
            (self.target, self.alpha)
        };
        self.alpha += (self.target - self.alpha) * delta_time / (self.fade_duration - self.elapsed);
        self.alpha = self.alpha.clamp(min_value, max_value);
        if delta_time > SMALL_NUMBER && (self.alpha - self.target).abs() < KINDA_SMALL_NUMBER {
            self.stop_fade();
        }
    }

    /// Convert the internal alpha value into the final volume for a curve.
    fn alpha_to_volume(alpha: f32, curve: EFaderCurve, starting_value: f32, target: f32) -> f32 {
        match curve {
            EFaderCurve::Linear => alpha,
            EFaderCurve::SCurve => {
                let normalized =
                    mapped_range_value_clamped(starting_value, target, 0.0, 1.0, alpha);
                let mut volume = 0.5 * dsp::fast_sin(PI * normalized - FRAC_PI_2) + 0.5;
                volume = mapped_range_value_clamped(0.0, 1.0, starting_value, target, volume);
                volume.max(0.0)
            }
            EFaderCurve::Sin => {
                let normalized =
                    mapped_range_value_clamped(starting_value, target, 0.0, 1.0, alpha);
                let volume = dsp::fast_sin(FRAC_PI_2 * normalized);
                mapped_range_value_clamped(0.0, 1.0, starting_value, target, volume).max(0.0)
            }
            EFaderCurve::Logarithmic => dsp::convert_to_linear(alpha),
            EFaderCurve::Count => 1.0,
        }
    }
}

/// Map a value through an input range to an output range with clamping.
fn mapped_range_value_clamped(
    input_min: f32,
    input_max: f32,
    output_min: f32,
    output_max: f32,
    value: f32,
) -> f32 {
    let range = input_max - input_min;
    if range.abs() <= SMALL_NUMBER {
        return output_min;
    }
    let alpha = ((value - input_min) / range).clamp(0.0, 1.0);
    output_min + alpha * (output_max - output_min)
}
