use crate::float_array_math;
use crate::osc::{EOsc, FOsc};
use std::collections::VecDeque;

/// Ring modulation effect with an internal oscillator or queued external source.
pub struct FRingModulation {
    external_patch: Option<VecDeque<f32>>,
    osc: FOsc,
    modulation_frequency: f32,
    modulation_depth: f32,
    dry_level: f32,
    wet_level: f32,
    scale: f32,
    num_channels: usize,
    modulation_buffer: Vec<f32>,
}

impl Default for FRingModulation {
    /// Create a ring modulator with the engine default modulation settings.
    fn default() -> Self {
        let modulation_depth = 0.5;
        let wet_level = 1.0;
        Self {
            external_patch: None,
            osc: FOsc::new(),
            modulation_frequency: 800.0,
            modulation_depth,
            dry_level: 0.0,
            wet_level,
            scale: wet_level * modulation_depth,
            num_channels: 0,
            modulation_buffer: Vec::new(),
        }
    }
}

impl FRingModulation {
    /// Create a ring modulator with the engine default settings.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initialize the oscillator and channel count.
    pub fn init(&mut self, in_sample_rate: f32, in_num_channels: i32) {
        let _ = self.osc.init(in_sample_rate, 0, None, 0);
        self.osc.set_frequency(self.modulation_frequency);
        self.osc.update();
        self.osc.start();
        self.num_channels = in_num_channels.max(0) as usize;
    }

    /// Select the oscillator waveform used when no external patch is active.
    pub fn set_modulator_wave_type(&mut self, in_type: EOsc) {
        self.osc.set_type(in_type);
    }

    /// Set the modulation frequency in hertz.
    pub fn set_modulation_frequency(&mut self, in_modulation_frequency: f32) {
        self.modulation_frequency = in_modulation_frequency.clamp(10.0, 10000.0);
        self.osc.set_frequency(self.modulation_frequency);
        self.osc.update();
    }

    /// Set the modulation depth.
    pub fn set_modulation_depth(&mut self, in_modulation_depth: f32) {
        self.modulation_depth = in_modulation_depth.clamp(-1.0, 1.0);
        self.update_scale();
    }

    /// Replace the external patch source with a queued sample buffer.
    pub fn set_external_patch_source(&mut self, in_patch: Option<Vec<f32>>) {
        self.external_patch = in_patch.map(VecDeque::from);
    }

    /// Set the dry signal level.
    pub fn set_dry_level(&mut self, in_dry_level: f32) {
        self.dry_level = in_dry_level;
    }

    /// Set the wet signal level.
    pub fn set_wet_level(&mut self, in_wet_level: f32) {
        self.wet_level = in_wet_level;
        self.update_scale();
    }

    /// Process one block of interleaved audio.
    pub fn process_audio(
        &mut self,
        in_buffer: &[f32],
        in_num_samples: i32,
        out_buffer: &mut [f32],
    ) {
        if self.num_channels == 0 || in_num_samples <= 0 {
            return;
        }
        let num_samples = (in_num_samples as usize)
            .min(in_buffer.len())
            .min(out_buffer.len());
        if num_samples == 0 {
            return;
        }
        let modulation_len = num_samples.saturating_mul(self.num_channels);
        if self.modulation_buffer.len() != modulation_len {
            self.modulation_buffer.clear();
            self.modulation_buffer.resize(modulation_len, 0.0);
        }
        if let Some(patch) = &mut self.external_patch {
            for slot in &mut self.modulation_buffer {
                *slot = patch.pop_front().unwrap_or(0.0);
            }
        } else {
            for slot in self.modulation_buffer.iter_mut().take(num_samples) {
                *slot = self.osc.generate(None);
            }
        }
        float_array_math::array_multiply_in_place(
            &mut self.modulation_buffer[..num_samples],
            &in_buffer[..num_samples],
        );
        float_array_math::array_weighted_sum(
            &in_buffer[..num_samples],
            self.dry_level,
            &self.modulation_buffer[..num_samples],
            self.scale,
            &mut out_buffer[..num_samples],
        );
    }

    /// Recompute the wet/depth combined scale.
    fn update_scale(&mut self) {
        self.scale = self.wet_level * self.modulation_depth;
    }
}
