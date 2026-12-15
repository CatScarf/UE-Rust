use crate::dsp;
use crate::modulation_matrix::{FModulationMatrixHandle, FPatchSource};

/// Envelope generator states.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EEnvelopeState {
    Off,
    Attack,
    Decay,
    Sustain,
    Release,
    Shutdown,
}

#[derive(Clone, Copy, Default)]
struct FEnvData {
    coefficient: f32,
    offset: f32,
    tco: f32,
    time_samples: f32,
}

/// An ADSR envelope generator with optional analog-style exponential curves.
pub struct FEnvelope {
    voice_id: usize,
    current_envelope_value: f32,
    sample_rate: f32,
    attack_time_msec: f32,
    decay_time_msec: f32,
    sustain_gain: f32,
    release_time_msec: f32,
    shutdown_time_msec: f32,
    shutdown_delta: f32,
    depth: f32,
    bias_depth: f32,
    attack_data: FEnvData,
    decay_data: FEnvData,
    release_data: FEnvData,
    current_state: EEnvelopeState,
    mod_matrix: Option<FModulationMatrixHandle>,
    env_source: FPatchSource,
    biased_env_source: FPatchSource,
    is_simulating_analog: bool,
    is_legato_mode: bool,
    is_retrigger_mode: bool,
    changed: bool,
    invert: bool,
    bias_invert: bool,
    current_cycle_is_ad_only: bool,
}

impl Default for FEnvelope {
    /// Create an envelope with the UE default timing and sustain values.
    fn default() -> Self {
        Self {
            voice_id: 0,
            current_envelope_value: 0.0,
            sample_rate: 44100.0,
            attack_time_msec: 100.0,
            decay_time_msec: 100.0,
            sustain_gain: 0.7,
            release_time_msec: 2000.0,
            shutdown_time_msec: 10.0,
            shutdown_delta: 0.0,
            depth: 1.0,
            bias_depth: 1.0,
            attack_data: FEnvData::default(),
            decay_data: FEnvData::default(),
            release_data: FEnvData::default(),
            current_state: EEnvelopeState::Off,
            mod_matrix: None,
            env_source: FPatchSource::default(),
            biased_env_source: FPatchSource::default(),
            is_simulating_analog: true,
            is_legato_mode: false,
            is_retrigger_mode: false,
            changed: true,
            invert: false,
            bias_invert: false,
            current_cycle_is_ad_only: false,
        }
    }
}

impl FEnvelope {
    /// Create an envelope with the UE default timing and sustain values.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initialize the envelope sample rate and optional modulation sources.
    pub fn init(
        &mut self,
        sample_rate: f32,
        voice_id: usize,
        mod_matrix: Option<FModulationMatrixHandle>,
        simulate_analog: bool,
    ) -> Result<(), String> {
        self.voice_id = voice_id;
        self.sample_rate = sample_rate;
        self.set_simulate_analog(simulate_analog);
        self.changed = true;
        self.mod_matrix = mod_matrix;
        if let Some(handle) = self.mod_matrix.clone() {
            let mut matrix = handle.borrow_mut();
            self.env_source = matrix.create_patch_source(voice_id)?;
            self.biased_env_source = matrix.create_patch_source(voice_id)?;
            self.env_source.set_name("EnvSource");
            self.biased_env_source.set_name("BiasedEnvSource");
        }
        Ok(())
    }

    /// Return the current envelope state.
    pub fn get_state(&self) -> EEnvelopeState {
        self.current_state
    }

    /// Select analog-style or digital exponential curve time constants.
    pub fn set_simulate_analog(&mut self, simulating_analog: bool) {
        self.is_simulating_analog = simulating_analog;
        self.changed = true;
    }

    /// Enable or disable legato triggering.
    pub fn set_legato(&mut self, legato_mode: bool) {
        self.is_legato_mode = legato_mode;
    }

    /// Select whether reset clears the current envelope value.
    pub fn set_retrigger(&mut self, retrigger: bool) {
        self.is_retrigger_mode = retrigger;
    }

    /// Return whether reset clears the current envelope value.
    pub fn is_retrigger(&self) -> bool {
        self.is_retrigger_mode
    }

    /// Start the envelope in the attack state unless legato prevents it.
    pub fn start(&mut self) {
        self.current_cycle_is_ad_only = self.sustain_gain <= dsp::SMALL_NUMBER;
        if self.is_legato_mode
            && self.current_state != EEnvelopeState::Off
            && self.current_state != EEnvelopeState::Release
        {
            return;
        }
        self.reset();
        self.current_state = EEnvelopeState::Attack;
    }

    /// Continue a playing envelope with a possibly different depth.
    pub fn start_legato(&mut self, new_depth: f32) {
        if self.depth <= dsp::SMALL_NUMBER && new_depth <= dsp::SMALL_NUMBER {
            return;
        }
        self.current_cycle_is_ad_only = self.sustain_gain <= dsp::SMALL_NUMBER;
        match self.current_state {
            EEnvelopeState::Attack => {
                if new_depth > self.depth {
                    self.current_envelope_value *= self.depth / new_depth;
                    self.depth = new_depth;
                    self.changed = true;
                }
            }
            EEnvelopeState::Decay => {
                if new_depth > self.depth * self.current_envelope_value {
                    self.current_state = EEnvelopeState::Attack;
                }
                self.current_envelope_value *= self.depth / new_depth;
                self.depth = new_depth;
                self.changed = true;
            }
            EEnvelopeState::Sustain => {
                if new_depth > self.depth * self.sustain_gain {
                    self.current_envelope_value *= self.depth / new_depth;
                    self.depth = new_depth;
                    self.current_state = EEnvelopeState::Attack;
                }
                self.changed = true;
            }
            EEnvelopeState::Release => {
                self.current_state = EEnvelopeState::Attack;
                if new_depth < self.depth * self.current_envelope_value {
                    self.current_state = EEnvelopeState::Decay;
                }
                self.current_envelope_value *= self.depth / new_depth;
                self.depth = new_depth;
                self.changed = true;
            }
            _ => {
                self.depth = new_depth;
                self.start();
            }
        }
    }

    /// Stop the envelope and enter release or decay as configured.
    pub fn stop(&mut self) {
        if self.current_envelope_value == 0.0 {
            self.current_state = EEnvelopeState::Off;
        } else if !self.current_cycle_is_ad_only {
            self.current_state = EEnvelopeState::Release;
        } else if self.current_state == EEnvelopeState::Attack {
            self.current_state = EEnvelopeState::Decay;
        }
    }

    /// Enter the fast shutdown state unless legato mode blocks it.
    pub fn shutdown(&mut self) {
        if self.is_legato_mode {
            return;
        }
        if self.current_envelope_value == 0.0 {
            self.current_state = EEnvelopeState::Off;
        } else {
            self.current_state = EEnvelopeState::Shutdown;
            self.shutdown_delta = -(1000.0 * self.current_envelope_value)
                / self.shutdown_time_msec
                / self.sample_rate;
        }
    }

    /// Immediately stop the envelope.
    pub fn kill(&mut self) {
        self.current_state = EEnvelopeState::Off;
    }

    /// Return true when the envelope is off.
    pub fn is_done(&self) -> bool {
        self.current_state == EEnvelopeState::Off
    }

    /// Reset envelope state and optionally clear the current value.
    pub fn reset(&mut self) {
        self.current_state = EEnvelopeState::Off;
        self.set_simulate_analog(self.is_simulating_analog);
        self.changed = true;
        if self.is_retrigger_mode {
            self.current_envelope_value = 0.0;
        }
    }

    /// Recompute exponential coefficients when parameters changed.
    pub fn update(&mut self) {
        if !self.changed {
            return;
        }
        self.changed = false;
        if self.is_simulating_analog {
            self.attack_data.tco = (-1.5f32).exp();
            self.decay_data.tco = (-4.95f32).exp();
        } else {
            self.attack_data.tco = 0.99999;
            self.decay_data.tco = (-11.05f32).exp();
        }
        self.release_data.tco = self.decay_data.tco;
        self.attack_data.time_samples = 0.001 * self.sample_rate * self.attack_time_msec;
        self.decay_data.time_samples = 0.001 * self.sample_rate * self.decay_time_msec;
        self.release_data.time_samples = 0.001 * self.sample_rate * self.release_time_msec;
        self.attack_data.coefficient = (-((1.0 + self.attack_data.tco) / self.attack_data.tco)
            .ln()
            / self.attack_data.time_samples)
            .exp();
        self.attack_data.offset =
            (1.0 + self.attack_data.tco) * (1.0 - self.attack_data.coefficient);
        self.decay_data.coefficient = (-((1.0 + self.decay_data.tco) / self.decay_data.tco).ln()
            / self.decay_data.time_samples)
            .exp();
        let decay_target = if self.current_cycle_is_ad_only {
            0.0
        } else {
            self.sustain_gain - self.decay_data.tco
        };
        self.decay_data.offset = decay_target * (1.0 - self.decay_data.coefficient);
        self.release_data.coefficient = (-((1.0 + self.release_data.tco) / self.release_data.tco)
            .ln()
            / self.release_data.time_samples)
            .exp();
        self.release_data.offset = -self.release_data.tco * (1.0 - self.release_data.coefficient);
    }

    /// Advance the envelope state machine by one sample.
    fn advance_state(&mut self) {
        match self.current_state {
            EEnvelopeState::Off => {
                if self.is_retrigger_mode {
                    self.current_envelope_value = 0.0;
                }
            }
            EEnvelopeState::Attack => {
                self.current_envelope_value = self.attack_data.offset
                    + self.current_envelope_value * self.attack_data.coefficient;
                self.current_envelope_value = dsp::flush_denormal(self.current_envelope_value);
                if self.current_envelope_value >= 1.0 || self.attack_time_msec <= 0.0 {
                    self.current_envelope_value = 1.0;
                    self.current_state = EEnvelopeState::Decay;
                }
            }
            EEnvelopeState::Decay => {
                self.current_envelope_value = self.decay_data.offset
                    + self.current_envelope_value * self.decay_data.coefficient;
                self.current_envelope_value = dsp::flush_denormal(self.current_envelope_value);
                if self.current_envelope_value <= self.sustain_gain || self.decay_time_msec <= 0.0 {
                    if !self.current_cycle_is_ad_only {
                        self.current_envelope_value = self.sustain_gain;
                        self.current_state = EEnvelopeState::Sustain;
                    } else if self.current_envelope_value <= dsp::SMALL_NUMBER {
                        self.current_state = EEnvelopeState::Off;
                    }
                }
            }
            EEnvelopeState::Sustain => {
                self.current_envelope_value = self.sustain_gain;
                if self.current_cycle_is_ad_only && self.sustain_gain <= dsp::SMALL_NUMBER {
                    self.current_state = EEnvelopeState::Off;
                }
            }
            EEnvelopeState::Release => {
                self.current_envelope_value = self.release_data.offset
                    + self.current_envelope_value * self.release_data.coefficient;
                self.current_envelope_value = dsp::flush_denormal(self.current_envelope_value);
                if self.current_envelope_value <= 0.0
                    || self.release_time_msec <= 0.0
                    || self.sustain_gain <= dsp::SMALL_NUMBER
                {
                    self.current_envelope_value = 0.0;
                    self.current_state = EEnvelopeState::Off;
                }
            }
            EEnvelopeState::Shutdown => {
                if self.is_retrigger_mode {
                    self.current_envelope_value += self.shutdown_delta;
                    self.current_envelope_value = dsp::flush_denormal(self.current_envelope_value);
                    if self.current_envelope_value <= 0.0 {
                        self.current_state = EEnvelopeState::Off;
                        self.current_envelope_value = 0.0;
                    }
                } else {
                    self.current_state = EEnvelopeState::Off;
                }
            }
        }
    }

    /// Generate the next envelope value and optionally its biased value.
    pub fn generate(&mut self, biased_output: Option<&mut f32>) -> f32 {
        self.update();
        self.advance_state();
        let mut current_biased_output = if self.bias_invert {
            1.0 - self.current_envelope_value
        } else {
            self.current_envelope_value
        };
        current_biased_output -= self.sustain_gain;
        current_biased_output *= self.bias_depth;
        let mut output_env_value = if self.invert {
            1.0 - self.current_envelope_value
        } else {
            self.current_envelope_value
        };
        output_env_value *= self.depth;
        if let Some(output) = biased_output {
            *output = current_biased_output;
        }
        if let Some(handle) = self.mod_matrix.clone() {
            let mut matrix = handle.borrow_mut();
            matrix.set_source_value(self.voice_id, &self.env_source, output_env_value);
            matrix.set_source_value(
                self.voice_id,
                &self.biased_env_source,
                current_biased_output,
            );
        }
        output_env_value
    }

    /// Set the attack time in milliseconds.
    pub fn set_attack_time(&mut self, attack_time_msec: f32) {
        self.changed |= !dsp::is_nearly_equal(self.attack_time_msec, attack_time_msec);
        self.attack_time_msec = attack_time_msec;
    }

    /// Set the decay time in milliseconds.
    pub fn set_decay_time(&mut self, decay_time_msec: f32) {
        self.changed |= !dsp::is_nearly_equal(self.decay_time_msec, decay_time_msec);
        self.decay_time_msec = decay_time_msec;
    }

    /// Set the sustain gain in linear units.
    pub fn set_sustain_gain(&mut self, sustain_gain: f32) {
        self.changed |= !dsp::is_nearly_equal(self.sustain_gain, sustain_gain);
        self.sustain_gain = sustain_gain;
    }

    /// Set the release time in milliseconds.
    pub fn set_release_time(&mut self, release_time_msec: f32) {
        self.changed |= !dsp::is_nearly_equal(self.release_time_msec, release_time_msec);
        self.release_time_msec = release_time_msec;
    }

    /// Invert the unipolar envelope output.
    pub fn set_invert(&mut self, invert: bool) {
        self.invert = invert;
    }

    /// Invert the biased envelope output.
    pub fn set_bias_invert(&mut self, bias_invert: bool) {
        self.bias_invert = bias_invert;
    }

    /// Set the envelope output depth.
    pub fn set_depth(&mut self, depth: f32) {
        self.depth = depth;
    }

    /// Set the biased output depth.
    pub fn set_bias_depth(&mut self, bias_depth: f32) {
        self.bias_depth = bias_depth;
    }
}

/// A sample-accurate attack-decay envelope generator.
pub struct FADEnvelope {
    current_sample_index: i32,
    starting_envelope_value: f32,
    current_envelope_value: f32,
    attack_time_seconds: f32,
    decay_time_seconds: f32,
    attack_sample_count: i32,
    decay_sample_count: i32,
    attack_curve_factor: f32,
    decay_curve_factor: f32,
    sample_rate: f32,
    is_looping: bool,
}

impl Default for FADEnvelope {
    /// Create an idle attack-decay envelope.
    fn default() -> Self {
        Self {
            current_sample_index: -1,
            starting_envelope_value: 0.0,
            current_envelope_value: 0.0,
            attack_time_seconds: 0.0,
            decay_time_seconds: 0.1,
            attack_sample_count: 0,
            decay_sample_count: 0,
            attack_curve_factor: 1.0,
            decay_curve_factor: 1.0,
            sample_rate: 0.0,
            is_looping: false,
        }
    }
}

impl FADEnvelope {
    /// Create an idle attack-decay envelope.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initialize the envelope sample rate and sample counts.
    pub fn init(&mut self, sample_rate: i32) {
        self.sample_rate = sample_rate as f32;
        self.set_attack_time_seconds(self.attack_time_seconds);
        self.set_decay_time_seconds(self.decay_time_seconds);
    }

    /// Set the attack time in seconds.
    pub fn set_attack_time_seconds(&mut self, attack_time_seconds: f32) {
        self.attack_time_seconds = attack_time_seconds.max(0.0);
        self.attack_sample_count = (self.sample_rate * self.attack_time_seconds) as i32;
    }

    /// Set the decay time in seconds.
    pub fn set_decay_time_seconds(&mut self, decay_time_seconds: f32) {
        self.decay_time_seconds = decay_time_seconds.max(0.0);
        self.decay_sample_count = (self.sample_rate * self.decay_time_seconds) as i32;
    }

    /// Set the attack curve exponent.
    pub fn set_attack_curve_factor(&mut self, attack_curve: f32) {
        self.attack_curve_factor = attack_curve.max(dsp::KINDA_SMALL_NUMBER);
    }

    /// Set the decay curve exponent.
    pub fn set_decay_curve_factor(&mut self, decay_curve: f32) {
        self.decay_curve_factor = decay_curve.max(dsp::KINDA_SMALL_NUMBER);
    }

    /// Enable or disable looping after decay completes.
    pub fn set_looping(&mut self, is_looping: bool) {
        self.is_looping = is_looping;
    }

    /// Return whether the envelope loops.
    pub fn is_looping(&self) -> bool {
        self.is_looping
    }

    /// Trigger a new attack phase from the current value.
    pub fn attack(&mut self) {
        self.current_sample_index = 0;
        self.starting_envelope_value = self.current_envelope_value;
    }

    /// Generate envelope samples into a buffer for a frame range.
    pub fn get_next_envelope_out_buffer(
        &mut self,
        start_frame: i32,
        end_frame: i32,
        out_finished_frames: &mut Vec<i32>,
        out_envelope: &mut [f32],
    ) {
        if self.current_sample_index == -1 {
            return;
        }
        for frame in start_frame..end_frame {
            let index = frame as usize;
            if self.current_sample_index <= self.attack_sample_count {
                let envelope_left = 1.0 - self.starting_envelope_value;
                let attack_fraction =
                    self.current_sample_index as f32 / self.attack_sample_count as f32;
                self.current_sample_index += 1;
                self.current_envelope_value = self.starting_envelope_value
                    + envelope_left * attack_fraction.powf(self.attack_curve_factor);
                out_envelope[index] = self.current_envelope_value;
            } else {
                let total_sample_count = self.attack_sample_count + self.decay_sample_count;
                if self.current_sample_index < total_sample_count {
                    let sample_count_in_decay =
                        self.current_sample_index - self.attack_sample_count;
                    self.current_sample_index += 1;
                    let decay_fraction =
                        sample_count_in_decay as f32 / self.decay_sample_count as f32;
                    self.current_envelope_value = decay_fraction.powf(self.decay_curve_factor);
                    out_envelope[index] = self.current_envelope_value;
                } else if self.is_looping {
                    self.attack();
                    out_envelope[index] = 0.0;
                    self.current_sample_index += 1;
                    out_finished_frames.push(frame);
                } else {
                    let num_samples_left = end_frame - frame;
                    if num_samples_left > 0 {
                        out_envelope[index..index + num_samples_left as usize].fill(0.0);
                    }
                    self.current_sample_index = -1;
                    out_finished_frames.push(frame);
                    break;
                }
            }
        }
    }

    /// Generate one control-rate envelope value for a frame range.
    pub fn get_next_envelope_out_scalar(
        &mut self,
        start_frame: i32,
        _end_frame: i32,
        out_finished_frames: &mut Vec<i32>,
        out_envelope: &mut f32,
    ) {
        if start_frame > 0 || self.current_sample_index == -1 {
            *out_envelope = 0.0;
            return;
        }
        if self.current_sample_index < self.attack_sample_count {
            let envelope_left = 1.0 - self.starting_envelope_value;
            let attack_fraction =
                self.current_sample_index as f32 / self.attack_sample_count as f32;
            self.current_sample_index += 1;
            self.current_envelope_value = self.starting_envelope_value
                + envelope_left * attack_fraction.powf(self.attack_curve_factor);
            *out_envelope = self.current_envelope_value;
        } else {
            let total_env_sample_count = self.attack_sample_count + self.decay_sample_count;
            if self.current_sample_index < total_env_sample_count {
                let sample_count_in_decay = self.current_sample_index - self.attack_sample_count;
                self.current_sample_index += 1;
                let decay_fraction = sample_count_in_decay as f32 / self.decay_sample_count as f32;
                self.current_envelope_value = 1.0 - decay_fraction.powf(self.decay_curve_factor);
                *out_envelope = self.current_envelope_value;
            } else if self.is_looping {
                self.current_sample_index = 0;
                out_finished_frames.push(0);
            } else {
                self.current_sample_index = -1;
                *out_envelope = 0.0;
                out_finished_frames.push(0);
            }
        }
    }

    /// Generate one control-rate value and report whether the cycle finished.
    pub fn get_next_envelope_out(&mut self, out_envelope: &mut f32) -> bool {
        let mut finished_frames = Vec::new();
        self.get_next_envelope_out_scalar(0, 1, &mut finished_frames, out_envelope);
        !finished_frames.is_empty()
    }
}
