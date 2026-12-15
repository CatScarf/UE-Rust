use crate::dsp;
use crate::modulation_matrix::{FModulationMatrixHandle, FPatchSource};
use crate::osc::IOscBase;
use std::time::{SystemTime, UNIX_EPOCH};

/// The available low-frequency oscillator waveforms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ELFO {
    Sine,
    UpSaw,
    DownSaw,
    Square,
    Triangle,
    Exponential,
    RandomSampleHold,
}

/// The low-frequency oscillator play modes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ELFOMode {
    Sync,
    OneShot,
    Free,
}

/// A low-frequency oscillator that wraps the oscillator base state.
pub struct FLFO {
    base: IOscBase,
    lfo_type: ELFO,
    lfo_mode: ELFOMode,
    exponential_factor: f32,
    rsh_counter: u32,
    rsh_value: f32,
    mod_scale: f32,
    mod_add: f32,
    last_output: f32,
    loop_count: f32,
    quad_last_output: f32,
    phase_offset: f32,
    bipolar: bool,
    mod_normal_phase: FPatchSource,
    mod_quad_phase: FPatchSource,
    rng_state: u32,
}

impl Default for FLFO {
    /// Create a bipolar sine LFO in sync mode.
    fn default() -> Self {
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos() as u32)
            .unwrap_or(0x1234_5678);
        Self {
            base: IOscBase::new(),
            lfo_type: ELFO::Sine,
            lfo_mode: ELFOMode::Sync,
            exponential_factor: 3.5,
            rsh_counter: u32::MAX,
            rsh_value: 0.0,
            mod_scale: 1.0,
            mod_add: 0.0,
            last_output: 0.0,
            loop_count: 0.0,
            quad_last_output: 0.0,
            phase_offset: 0.0,
            bipolar: true,
            mod_normal_phase: FPatchSource::default(),
            mod_quad_phase: FPatchSource::default(),
            rng_state: seed,
        }
    }
}

impl FLFO {
    /// Create a bipolar sine LFO in sync mode.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initialize the LFO sample rate and optional modulation sources.
    pub fn init(
        &mut self,
        sample_rate: f32,
        voice_id: usize,
        mod_matrix: Option<FModulationMatrixHandle>,
        mod_matrix_stage: i32,
    ) -> Result<(), String> {
        self.base
            .init(sample_rate, voice_id, mod_matrix, mod_matrix_stage)?;
        if let Some(handle) = self.base.mod_matrix.clone() {
            let mut matrix = handle.borrow_mut();
            self.mod_normal_phase = matrix.create_patch_source(voice_id)?;
            self.mod_quad_phase = matrix.create_patch_source(voice_id)?;
            self.mod_normal_phase.set_name("ModNormalPhase");
            self.mod_quad_phase.set_name("ModQuadPhase");
        }
        Ok(())
    }

    /// Start the LFO according to its play mode.
    pub fn start(&mut self) {
        if self.lfo_mode == ELFOMode::Sync || self.lfo_mode == ELFOMode::OneShot {
            self.reset();
        } else if !self.base.is_playing {
            self.reset_phase();
        }
        self.base.is_playing = true;
    }

    /// Stop the LFO.
    pub fn stop(&mut self) {
        self.base.is_playing = false;
    }

    /// Reset the oscillator base, phase and sample-and-hold state.
    pub fn reset(&mut self) {
        self.base.reset();
        self.reset_phase();
        self.rsh_value = 0.0;
        self.rsh_counter = u32::MAX;
    }

    /// Reset the LFO phase to the waveform's zero-crossing start.
    pub fn reset_phase(&mut self) {
        self.loop_count = 0.0;
        self.base.phase = match self.lfo_type {
            ELFO::Sine | ELFO::Triangle => {
                if self.bipolar {
                    0.25
                } else {
                    0.0
                }
            }
            ELFO::DownSaw | ELFO::UpSaw => {
                if self.bipolar {
                    0.5
                } else {
                    0.0
                }
            }
            ELFO::Exponential => {
                if self.bipolar {
                    0.5f32.powf(1.0 / self.exponential_factor)
                } else {
                    0.0
                }
            }
            ELFO::RandomSampleHold | ELFO::Square => 0.0,
        };
    }

    /// Select bipolar or unipolar output.
    pub fn set_bipolar(&mut self, bipolar: bool) {
        self.bipolar = bipolar;
    }

    /// Set a positive phase offset in cycles.
    pub fn set_phase_offset(&mut self, offset: f32) {
        self.phase_offset = offset.max(0.0) % 1.0;
    }

    /// Set the LFO waveform type.
    pub fn set_type(&mut self, lfo_type: ELFO) {
        self.lfo_type = lfo_type;
    }

    /// Return the LFO waveform type.
    pub fn get_type(&self) -> ELFO {
        self.lfo_type
    }

    /// Set the LFO play mode.
    pub fn set_mode(&mut self, lfo_mode: ELFOMode) {
        self.lfo_mode = lfo_mode;
    }

    /// Return the LFO play mode.
    pub fn get_mode(&self) -> ELFOMode {
        self.lfo_mode
    }

    /// Set the exponential curve factor.
    pub fn set_exponential_factor(&mut self, exponential_factor: f32) {
        self.exponential_factor = exponential_factor.max(dsp::SMALL_NUMBER);
    }

    /// Return the modulation source for the normal-phase output.
    pub fn get_mod_source_normal_phase(&self) -> FPatchSource {
        self.mod_normal_phase.clone()
    }

    /// Return the modulation source for the quadrature-phase output.
    pub fn get_mod_source_quad_phase(&self) -> FPatchSource {
        self.mod_quad_phase.clone()
    }

    /// Generate the next LFO sample with an optional quadrature-phase output.
    pub fn generate(&mut self, quad_phase_output: Option<&mut f32>) -> f32 {
        if !self.base.is_playing {
            if let Some(output) = quad_phase_output {
                *output = self.quad_last_output;
            }
            return self.last_output;
        }
        self.base.wrap_phase();
        let phase = self.base.get_phase();
        self.last_output = self.compute_lfo(phase, quad_phase_output);
        self.loop_count += self.base.phase_inc;
        self.base.update_phase();
        if self.lfo_mode == ELFOMode::OneShot && self.loop_count >= 1.0 {
            self.base.is_playing = false;
            self.loop_count = 0.0;
        }
        self.last_output
    }

    /// Evaluate the LFO waveform for one phase value.
    fn compute_lfo(&mut self, in_phase: f32, out_quad: Option<&mut f32>) -> f32 {
        let cur_phase = (in_phase + self.phase_offset) % 1.0;
        let quad_phase = (in_phase + self.phase_offset + 0.25) % 1.0;
        let (mut output, mut quad_output) = match self.lfo_type {
            ELFO::Sine => (
                Self::compute_sine(cur_phase),
                Self::compute_sine(quad_phase),
            ),
            ELFO::UpSaw => (cur_phase, quad_phase),
            ELFO::DownSaw => (1.0 - cur_phase, 1.0 - quad_phase),
            ELFO::Square => {
                let pulse_width = self.base.pulse_width;
                (
                    if cur_phase > pulse_width { 0.0 } else { 1.0 },
                    if quad_phase > pulse_width { 0.0 } else { 1.0 },
                )
            }
            ELFO::Triangle => (
                1.0 - dsp::get_bipolar(cur_phase).abs(),
                1.0 - dsp::get_bipolar(quad_phase).abs(),
            ),
            ELFO::Exponential => (
                cur_phase.powf(self.exponential_factor),
                quad_phase.powf(self.exponential_factor),
            ),
            ELFO::RandomSampleHold => {
                let frequency_threshold = self.base.sample_rate / self.base.freq;
                if self.rsh_counter > frequency_threshold as u32 {
                    self.rsh_counter = 0;
                    self.rsh_value = self.next_random();
                } else {
                    self.rsh_counter = self.rsh_counter.wrapping_add(1);
                }
                (self.rsh_value, self.rsh_value)
            }
        };
        if self.bipolar {
            output = dsp::get_bipolar(output);
            quad_output = dsp::get_bipolar(quad_output);
        }
        let max_gain = self.base.gain * self.base.external_gain_mod;
        output *= max_gain;
        quad_output *= max_gain;
        if let Some(handle) = self.base.mod_matrix.clone() {
            {
                let matrix = handle.borrow();
                if let Some(value) =
                    matrix.get_destination_value(self.base.voice_id, &self.base.mod_scale_dest)
                {
                    self.mod_add = value;
                }
                if let Some(value) =
                    matrix.get_destination_value(self.base.voice_id, &self.base.mod_add_dest)
                {
                    self.mod_scale = value;
                }
            }
            output = output * self.mod_scale + self.mod_add;
            quad_output = quad_output * self.mod_scale + self.mod_add;
            let mut matrix = handle.borrow_mut();
            matrix.set_source_value(self.base.voice_id, &self.mod_normal_phase, output);
            matrix.set_source_value(self.base.voice_id, &self.mod_quad_phase, quad_output);
        }
        self.quad_last_output = quad_output;
        if let Some(output) = out_quad {
            *output = quad_output;
        }
        output
    }

    /// Evaluate the unipolar sine LFO helper.
    fn compute_sine(input_phase: f32) -> f32 {
        let mut phase = input_phase;
        if phase > 0.5 {
            phase -= 1.0;
        }
        let angle = 2.0 * phase * dsp::PI;
        0.5 * dsp::fast_sin(angle) + 0.5
    }

    /// Generate one pseudo-random fraction for sample-and-hold mode.
    fn next_random(&mut self) -> f32 {
        self.rng_state = self
            .rng_state
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        let bits = 0x3F80_0000u32 | (self.rng_state >> 9);
        f32::from_bits(bits) - 1.0
    }

    /// Set the base frequency.
    pub fn set_frequency(&mut self, frequency: f32) {
        self.base.set_frequency(frequency);
    }

    /// Set the external frequency modulation.
    pub fn set_frequency_mod(&mut self, frequency_mod: f32) {
        self.base.set_frequency_mod(frequency_mod);
    }

    /// Recompute the oscillator frequency and pulse width.
    pub fn update(&mut self) {
        self.base.update();
    }

    /// Set the base pulse width.
    pub fn set_pulse_width(&mut self, pulse_width: f32) {
        self.base.set_pulse_width(pulse_width);
    }
}
