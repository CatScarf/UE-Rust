use crate::dsp;
use crate::envelope_follower::{
    EPeakMode, FInlineEnvelopeFollower, FInlineEnvelopeFollowerInitParams,
};

const MIN_VOLUME_DECIBELS: f32 = -160.0;
const MIN_FILTER_FREQUENCY: f32 = 20.0;

/// Selects the shape of the dynamic state-variable output filter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EDynamicFilterType {
    Bell,
    LowShelf,
    HighShelf,
}

/// Linear-trap state-variable filter coefficients.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FSVFCoefficients {
    pub g: f32,
    pub k: f32,
    pub a0: f32,
    pub a1: f32,
    pub a2: f32,
    pub a3: f32,
    pub m0: f32,
    pub m1: f32,
    pub m2: f32,
}

impl Default for FSVFCoefficients {
    /// Create neutral state-variable coefficients.
    fn default() -> Self {
        Self {
            g: 0.0,
            k: 0.0,
            a0: 1.0,
            a1: 0.0,
            a2: 0.0,
            a3: 0.0,
            m0: 1.0,
            m1: 0.0,
            m2: 0.0,
        }
    }
}

/// State variables for one linear-trap state-variable filter.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FSVFState {
    pub v1: f32,
    pub v2: f32,
    pub v3: f32,
    pub z1: f32,
    pub z2: f32,
}

impl FSVFState {
    /// Process one sample through the linear-trap state-variable filter.
    pub fn process_sample(&mut self, coeffs: &FSVFCoefficients, in_sample: f32) {
        self.v3 = in_sample - self.z2;
        self.v1 = (coeffs.a1 * self.z1) + (coeffs.a2 * self.v3);
        self.v2 = self.z2 + (coeffs.a2 * self.z1) + coeffs.a3 * self.v3;
        self.z1 = 2.0 * self.v1 - self.z1;
        self.z2 = 2.0 * self.v2 - self.z2;
    }
}

/// Dynamic state-variable filter keyed by a separate envelope-filtered signal.
pub struct FDynamicStateVariableFilter {
    sample_rate: f32,
    one_over_sample_rate: f32,
    num_channels: i32,
    filter_type: EDynamicFilterType,
    frequency: f32,
    q: f32,
    one_over_q: f32,
    threshold_db: f32,
    dynamic_range_db: f32,
    ratio: f32,
    gain_db: f32,
    knee: f32,
    half_knee: f32,
    scaled_gain_linear: f32,
    slope_factor: f32,
    b_needs_update: bool,
    envelope: FInlineEnvelopeFollower,
    key_filter_state: FSVFState,
    filter_state: Vec<FSVFState>,
    key_vars: FSVFCoefficients,
    output_vars: FSVFCoefficients,
    knee_points: [[f32; 2]; 2],
}

impl Default for FDynamicStateVariableFilter {
    /// Create the filter with the engine default settings.
    fn default() -> Self {
        Self {
            sample_rate: 48000.0,
            one_over_sample_rate: 1.0 / 48000.0,
            num_channels: 0,
            filter_type: EDynamicFilterType::Bell,
            frequency: 1000.0,
            q: 1.0,
            one_over_q: 1.0,
            threshold_db: -12.0,
            dynamic_range_db: 0.0,
            ratio: 1.5,
            gain_db: 1.0,
            knee: 12.0,
            half_knee: 6.0,
            scaled_gain_linear: 1.0,
            slope_factor: 0.0,
            b_needs_update: true,
            envelope: FInlineEnvelopeFollower::default(),
            key_filter_state: FSVFState::default(),
            filter_state: Vec::new(),
            key_vars: FSVFCoefficients::default(),
            output_vars: FSVFCoefficients::default(),
            knee_points: [[0.0; 2]; 2],
        }
    }
}

impl FDynamicStateVariableFilter {
    /// Initialize the filter for a sample rate and channel count.
    pub fn init(&mut self, in_sample_rate: f32, in_num_channels: i32) {
        self.sample_rate = in_sample_rate;
        self.one_over_sample_rate = if in_sample_rate != 0.0 {
            1.0 / in_sample_rate
        } else {
            0.0
        };
        self.num_channels = in_num_channels;
        self.filter_state = vec![FSVFState::default(); in_num_channels.max(0) as usize];
        self.key_vars.g = (dsp::PI
            * self
                .frequency
                .clamp(MIN_FILTER_FREQUENCY, self.sample_rate * 0.5 - 1.0)
            * self.one_over_sample_rate)
            .tan();
        self.b_needs_update = true;
        self.knee_points = [[0.0; 2]; 2];
        self.reset();
        let params = FInlineEnvelopeFollowerInitParams {
            sample_rate: in_sample_rate,
            ..FInlineEnvelopeFollowerInitParams::default()
        };
        self.envelope.init(&params);
    }

    /// Reset all state-variable filter states.
    pub fn reset(&mut self) {
        for state in &mut self.filter_state {
            *state = FSVFState::default();
        }
        self.key_filter_state = FSVFState::default();
    }

    /// Process a block using the input signal as its own key.
    pub fn process_audio(
        &mut self,
        in_samples: &[f32],
        out_samples: &mut [f32],
        in_num_samples: usize,
    ) {
        self.process_audio_with_key(in_samples, out_samples, in_samples, in_num_samples);
    }

    /// Process a block using a separate key signal.
    pub fn process_audio_with_key(
        &mut self,
        in_samples: &[f32],
        out_samples: &mut [f32],
        key_samples: &[f32],
        in_num_samples: usize,
    ) {
        if self.b_needs_update {
            self.update_settings();
        }
        match self.filter_type {
            EDynamicFilterType::Bell => {
                self.process_bell(in_samples, out_samples, key_samples, in_num_samples);
            }
            EDynamicFilterType::LowShelf => {
                self.process_low_shelf(in_samples, out_samples, key_samples, in_num_samples);
            }
            EDynamicFilterType::HighShelf => {
                self.process_high_shelf(in_samples, out_samples, key_samples, in_num_samples);
            }
        }
    }

    /// Process a block through the bell dynamic filter.
    pub fn process_bell(
        &mut self,
        in_samples: &[f32],
        out_samples: &mut [f32],
        key_samples: &[f32],
        in_num_samples: usize,
    ) {
        self.process_block_bell(in_samples, out_samples, key_samples, in_num_samples);
    }

    /// Process a block through the low-shelf dynamic filter.
    pub fn process_low_shelf(
        &mut self,
        in_samples: &[f32],
        out_samples: &mut [f32],
        key_samples: &[f32],
        in_num_samples: usize,
    ) {
        self.process_block_low_shelf(in_samples, out_samples, key_samples, in_num_samples);
    }

    /// Process a block through the high-shelf dynamic filter.
    pub fn process_high_shelf(
        &mut self,
        in_samples: &[f32],
        out_samples: &mut [f32],
        key_samples: &[f32],
        in_num_samples: usize,
    ) {
        self.process_block_high_shelf(in_samples, out_samples, key_samples, in_num_samples);
    }

    /// Set the filter cutoff frequency.
    pub fn set_frequency(&mut self, in_frequency: f32) {
        if !dsp::is_nearly_equal(self.frequency, in_frequency) {
            self.frequency = in_frequency.clamp(MIN_FILTER_FREQUENCY, self.sample_rate * 0.5 - 1.0);
            self.key_vars.g = (dsp::PI * self.frequency * self.one_over_sample_rate).tan();
            self.b_needs_update = true;
        }
    }

    /// Set the filter Q.
    pub fn set_q(&mut self, in_q: f32) {
        if !dsp::is_nearly_equal(in_q, self.q) {
            self.q = in_q.clamp(dsp::KINDA_SMALL_NUMBER, 50.0);
            self.one_over_q = 1.0 / self.q;
            self.b_needs_update = true;
        }
    }

    /// Set the filter gain in decibels.
    pub fn set_gain(&mut self, in_gain: f32) {
        if !dsp::is_nearly_equal(self.gain_db, in_gain) {
            self.gain_db = in_gain.clamp(MIN_VOLUME_DECIBELS, -MIN_VOLUME_DECIBELS);
            self.b_needs_update = true;
        }
    }

    /// Select the filter shape.
    pub fn set_filter_type(&mut self, in_filter_type: EDynamicFilterType) {
        if self.filter_type != in_filter_type {
            self.b_needs_update = true;
            self.filter_type = in_filter_type;
        }
    }

    /// Set the envelope follower's analog mode.
    pub fn set_analog(&mut self, b_in_analog: bool) {
        self.envelope.set_analog(b_in_analog);
    }

    /// Set the envelope follower attack time in milliseconds.
    pub fn set_attack_time(&mut self, in_attack_time: f32) {
        self.envelope
            .set_attack_time(in_attack_time.clamp(0.0, f32::MAX));
    }

    /// Set the envelope follower release time in milliseconds.
    pub fn set_release_time(&mut self, in_release_time: f32) {
        self.envelope
            .set_release_time(in_release_time.clamp(0.0, f32::MAX));
    }

    /// Set the dynamic threshold in decibels.
    pub fn set_threshold(&mut self, in_threshold_db: f32) {
        self.threshold_db = in_threshold_db.clamp(MIN_VOLUME_DECIBELS, 0.0);
    }

    /// Set the envelope follower analysis mode.
    pub fn set_env_mode(&mut self, in_mode: EPeakMode) {
        self.envelope.set_mode(in_mode);
    }

    /// Set the maximum dynamic range in decibels.
    pub fn set_dynamic_range(&mut self, in_dynamic_range: f32) {
        self.dynamic_range_db = in_dynamic_range.clamp(MIN_VOLUME_DECIBELS, -MIN_VOLUME_DECIBELS);
    }

    /// Set the compressor slope ratio.
    pub fn set_ratio(&mut self, in_ratio: f32) {
        self.ratio = in_ratio.clamp(1.0 + dsp::KINDA_SMALL_NUMBER, 100.0);
        self.slope_factor = 1.0 - 1.0 / self.ratio;
    }

    /// Set the compressor knee width in decibels.
    pub fn set_knee(&mut self, in_knee: f32) {
        self.knee = in_knee.clamp(0.0, -MIN_VOLUME_DECIBELS);
        self.half_knee = self.knee * 0.5;
    }

    /// Return the current linear gain reduction value.
    pub fn get_gain_reduction(&self) -> f32 {
        self.scaled_gain_linear * 2.0
    }

    /// Update cached filter coefficients from the current parameters.
    fn update_settings(&mut self) {
        self.update_pre_filter_variables();
        self.update_post_filter_variables();
        self.b_needs_update = false;
    }

    /// Rebuild the key filter coefficients.
    fn update_pre_filter_variables(&mut self) {
        self.key_vars.k = self.one_over_q;
        self.key_vars.a1 = 1.0 / (1.0 + self.key_vars.g * (self.key_vars.g + self.key_vars.k));
        self.key_vars.a2 = self.key_vars.g * self.key_vars.a1;
        self.key_vars.a3 = self.key_vars.g * self.key_vars.a2;
    }

    /// Rebuild the dynamic output filter coefficients.
    fn update_post_filter_variables(&mut self) {
        self.output_vars.a0 = self.scaled_gain_linear.max(dsp::KINDA_SMALL_NUMBER);
        if self.filter_type != EDynamicFilterType::Bell {
            self.output_vars.g = self.key_vars.g / self.output_vars.a0.sqrt();
            self.output_vars.k = self.one_over_q;
        } else {
            self.output_vars.g = self.key_vars.g;
            self.output_vars.k = self.one_over_q / self.output_vars.a0;
        }
        self.output_vars.a1 =
            1.0 / (1.0 + self.output_vars.g * (self.output_vars.g + self.output_vars.k));
        self.output_vars.a2 = self.output_vars.g * self.output_vars.a1;
        self.output_vars.a3 = self.output_vars.g * self.output_vars.a2;
        match self.filter_type {
            EDynamicFilterType::Bell => {
                self.output_vars.m0 = 1.0;
                self.output_vars.m1 =
                    self.output_vars.k * (self.output_vars.a0 * self.output_vars.a0 - 1.0);
                self.output_vars.m2 = self.output_vars.a0 * self.output_vars.a0 - 1.0;
            }
            EDynamicFilterType::LowShelf => {
                self.output_vars.m0 = 1.0;
                self.output_vars.m1 = self.output_vars.k * (self.output_vars.a0 - 1.0);
                self.output_vars.m2 = self.output_vars.a0 * self.output_vars.a0 - 1.0;
            }
            EDynamicFilterType::HighShelf => {
                self.output_vars.m0 = self.output_vars.a0 * self.output_vars.a0;
                self.output_vars.m1 =
                    self.output_vars.k * (1.0 - self.output_vars.a0) * self.output_vars.a0;
                self.output_vars.m2 = 1.0 - (self.output_vars.a0 * self.output_vars.a0);
            }
        }
    }

    /// Process a bell-mode block in 64-frame chunks.
    fn process_block_bell(
        &mut self,
        in_samples: &[f32],
        out_samples: &mut [f32],
        key_samples: &[f32],
        in_num_samples: usize,
    ) {
        let num_channels = self.num_channels;
        if num_channels <= 0 {
            return;
        }
        let block_samples = 64 * num_channels as usize;
        let mut start = 0usize;
        while start < in_num_samples {
            let end = (start + block_samples).min(in_num_samples);
            let mut envelope_val = 0.0f32;
            for sample_index in (start..end).step_by(num_channels as usize) {
                let mut mono_sum = 0.0f32;
                for channel in 0..num_channels {
                    mono_sum += key_samples
                        .get(sample_index + channel as usize)
                        .copied()
                        .unwrap_or(0.0);
                }
                self.key_filter_state
                    .process_sample(&self.key_vars, mono_sum);
                envelope_val = self.envelope.process_sample(self.key_filter_state.v1);
            }
            let gain = self.calc_gain(envelope_val);
            self.scaled_gain_linear = gain;
            self.update_post_filter_variables();
            for sample_index in (start..end).step_by(num_channels as usize) {
                for channel in 0..num_channels {
                    let index = sample_index + channel as usize;
                    let in_sample = in_samples.get(index).copied().unwrap_or(0.0);
                    if let Some(state) = self.filter_state.get_mut(channel as usize) {
                        state.process_sample(&self.output_vars, in_sample);
                        if let Some(out_sample) = out_samples.get_mut(index) {
                            *out_sample = in_sample + self.output_vars.m1 * state.v1;
                        }
                    }
                }
            }
            start = end;
        }
    }

    /// Process a low-shelf block in 64-frame chunks.
    fn process_block_low_shelf(
        &mut self,
        in_samples: &[f32],
        out_samples: &mut [f32],
        key_samples: &[f32],
        in_num_samples: usize,
    ) {
        let num_channels = self.num_channels;
        if num_channels <= 0 {
            return;
        }
        let block_samples = 64 * num_channels as usize;
        let mut start = 0usize;
        while start < in_num_samples {
            let end = (start + block_samples).min(in_num_samples);
            let mut envelope_val = 0.0f32;
            for sample_index in (start..end).step_by(num_channels as usize) {
                let mut mono_sum = 0.0f32;
                for channel in 0..num_channels {
                    mono_sum += key_samples
                        .get(sample_index + channel as usize)
                        .copied()
                        .unwrap_or(0.0);
                }
                self.key_filter_state
                    .process_sample(&self.key_vars, mono_sum);
                envelope_val = self.envelope.process_sample(self.key_filter_state.v2);
            }
            let gain = self.calc_gain(envelope_val);
            self.scaled_gain_linear = gain;
            self.update_post_filter_variables();
            for sample_index in (start..end).step_by(num_channels as usize) {
                for channel in 0..num_channels {
                    let index = sample_index + channel as usize;
                    let in_sample = in_samples.get(index).copied().unwrap_or(0.0);
                    if let Some(state) = self.filter_state.get_mut(channel as usize) {
                        state.process_sample(&self.output_vars, in_sample);
                        if let Some(out_sample) = out_samples.get_mut(index) {
                            *out_sample = in_sample
                                + self.output_vars.m1 * state.v1
                                + self.output_vars.m2 * state.v2;
                        }
                    }
                }
            }
            start = end;
        }
    }

    /// Process a high-shelf block in 64-frame chunks.
    fn process_block_high_shelf(
        &mut self,
        in_samples: &[f32],
        out_samples: &mut [f32],
        key_samples: &[f32],
        in_num_samples: usize,
    ) {
        let num_channels = self.num_channels;
        if num_channels <= 0 {
            return;
        }
        let block_samples = 64 * num_channels as usize;
        let mut start = 0usize;
        while start < in_num_samples {
            let end = (start + block_samples).min(in_num_samples);
            let mut envelope_val = 0.0f32;
            for sample_index in (start..end).step_by(num_channels as usize) {
                let mut mono_sum = 0.0f32;
                for channel in 0..num_channels {
                    mono_sum += key_samples
                        .get(sample_index + channel as usize)
                        .copied()
                        .unwrap_or(0.0);
                }
                self.key_filter_state
                    .process_sample(&self.key_vars, mono_sum);
                envelope_val = self.envelope.process_sample(
                    (self.key_vars.k * self.key_filter_state.v1) - self.key_filter_state.v2,
                );
            }
            let gain = self.calc_gain(envelope_val);
            self.scaled_gain_linear = gain;
            self.update_post_filter_variables();
            for sample_index in (start..end).step_by(num_channels as usize) {
                for channel in 0..num_channels {
                    let index = sample_index + channel as usize;
                    let in_sample = in_samples.get(index).copied().unwrap_or(0.0);
                    if let Some(state) = self.filter_state.get_mut(channel as usize) {
                        state.process_sample(&self.output_vars, in_sample);
                        if let Some(out_sample) = out_samples.get_mut(index) {
                            *out_sample = self.output_vars.m0 * in_sample
                                + self.output_vars.m1 * state.v1
                                + self.output_vars.m2 * state.v2;
                        }
                    }
                }
            }
            start = end;
        }
    }

    /// Compute the linear dynamic gain from one key envelope value.
    fn calc_gain(&mut self, key_envelope: f32) -> f32 {
        let env_db = dsp::convert_to_decibels(key_envelope);
        let mut dynamic_gain = 0.0f32;
        if env_db > self.threshold_db - self.half_knee {
            let mut local_slope_factor = self.slope_factor;
            if self.half_knee > 0.0 && env_db < self.threshold_db + self.half_knee {
                self.knee_points[0] = [self.threshold_db - self.half_knee, 0.0];
                self.knee_points[1] = [
                    (self.threshold_db + self.half_knee).min(0.0),
                    local_slope_factor,
                ];
                local_slope_factor = dsp::lagrangian_interpolation(&self.knee_points, env_db);
            }
            dynamic_gain = (local_slope_factor * (self.threshold_db - env_db)).min(0.0);
            dynamic_gain =
                dynamic_gain.max(-self.dynamic_range_db.abs()) * ue_sign(-self.dynamic_range_db);
        }
        dsp::convert_to_linear(0.5 * (self.gain_db + dynamic_gain))
    }
}

/// Return the sign of a float using the UE convention where zero is neutral.
fn ue_sign(value: f32) -> f32 {
    if value > 0.0 {
        1.0
    } else if value < 0.0 {
        -1.0
    } else {
        0.0
    }
}
