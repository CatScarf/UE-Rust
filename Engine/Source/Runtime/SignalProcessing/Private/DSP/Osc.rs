use crate::dsp::{self, FExponentialEase};
use crate::modulation_matrix::{FModulationMatrixHandle, FPatchDestination};
use crate::noise::FWhiteNoise;

/// Frequency modulation inputs shared by all oscillators.
pub struct FOscFrequencyMod {
    pub scale: f32,
    pub external_mod: f32,
    pub modulation: f32,
    pub detune: f32,
    pub pitch_bend: f32,
    pub octave: f32,
    pub semitones: f32,
    pub cents: f32,
}

impl Default for FOscFrequencyMod {
    /// Create neutral frequency modulation inputs.
    fn default() -> Self {
        Self {
            scale: 1.0,
            external_mod: 0.0,
            modulation: 0.0,
            detune: 0.0,
            pitch_bend: 0.0,
            octave: 0.0,
            semitones: 0.0,
            cents: 0.0,
        }
    }
}

/// Shared oscillator state, phase management and frequency modulation.
pub struct IOscBase {
    pub(crate) voice_id: usize,
    pub(crate) sample_rate: f32,
    pub(crate) nyquist: f32,
    pub(crate) freq: f32,
    pub(crate) base_freq: f32,
    pub(crate) freq_data: FOscFrequencyMod,
    pub(crate) gain: f32,
    pub(crate) external_gain_mod: f32,
    pub(crate) phase: f32,
    pub(crate) phase_inc: f32,
    pub(crate) pulse_width_base: f32,
    pub(crate) pulse_width_mod: f32,
    pub(crate) pulse_width: f32,
    pub(crate) mod_matrix: Option<FModulationMatrixHandle>,
    pub(crate) mod_frequency_dest: FPatchDestination,
    pub(crate) mod_pulse_width_dest: FPatchDestination,
    pub(crate) mod_gain_dest: FPatchDestination,
    pub(crate) mod_scale_dest: FPatchDestination,
    pub(crate) mod_add_dest: FPatchDestination,
    pub(crate) is_playing: bool,
    pub(crate) changed: bool,
    is_sync: bool,
}

impl Default for IOscBase {
    /// Create an oscillator base with the UE default settings.
    fn default() -> Self {
        Self {
            voice_id: 0,
            sample_rate: 44100.0,
            nyquist: 22050.0,
            freq: 440.0,
            base_freq: 1.0,
            freq_data: FOscFrequencyMod::default(),
            gain: 1.0,
            external_gain_mod: 1.0,
            phase: 0.0,
            phase_inc: 0.0,
            pulse_width_base: 0.5,
            pulse_width_mod: 0.0,
            pulse_width: 0.0,
            mod_matrix: None,
            mod_frequency_dest: FPatchDestination::default(),
            mod_pulse_width_dest: FPatchDestination::default(),
            mod_gain_dest: FPatchDestination::default(),
            mod_scale_dest: FPatchDestination::default(),
            mod_add_dest: FPatchDestination::default(),
            is_playing: false,
            changed: false,
            is_sync: false,
        }
    }
}

impl IOscBase {
    /// Create an oscillator base with the UE default settings.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initialize the oscillator sample rate and optional modulation destinations.
    pub fn init(
        &mut self,
        sample_rate: f32,
        voice_id: usize,
        mod_matrix: Option<FModulationMatrixHandle>,
        mod_matrix_stage: i32,
    ) -> Result<(), String> {
        self.voice_id = voice_id;
        self.set_sample_rate(sample_rate);
        self.changed = true;
        self.mod_matrix = mod_matrix;
        if let Some(handle) = self.mod_matrix.clone() {
            let mut matrix = handle.borrow_mut();
            self.mod_frequency_dest =
                matrix.create_patch_destination(voice_id, mod_matrix_stage, 50.0)?;
            self.mod_pulse_width_dest =
                matrix.create_patch_destination(voice_id, mod_matrix_stage, 1.0)?;
            self.mod_gain_dest =
                matrix.create_patch_destination(voice_id, mod_matrix_stage, 1.0)?;
            self.mod_add_dest =
                matrix.create_patch_destination(voice_id, mod_matrix_stage, 50.0)?;
            self.mod_scale_dest =
                matrix.create_patch_destination(voice_id, mod_matrix_stage, 1.0)?;
            self.mod_frequency_dest.set_name("ModFrequencyDest");
            self.mod_pulse_width_dest.set_name("ModPulseWidthDest");
            self.mod_gain_dest.set_name("ModGainDest");
            self.mod_add_dest.set_name("ModAddDest");
            self.mod_scale_dest.set_name("ModScaleDest");
        }
        Ok(())
    }

    /// Set the base frequency.
    pub fn set_frequency(&mut self, frequency: f32) {
        if frequency != self.base_freq {
            self.base_freq = frequency;
            self.changed = true;
        }
    }

    /// Set the external frequency modulation.
    pub fn set_frequency_mod(&mut self, freq_mod: f32) {
        if freq_mod != self.freq_data.external_mod {
            self.freq_data.external_mod = freq_mod;
            self.changed = true;
        }
    }

    /// Set the base frequency from a MIDI note number.
    pub fn set_note(&mut self, note: f32) {
        let midi_freq = dsp::get_frequency_from_midi(note);
        self.set_frequency(midi_freq);
    }

    /// Set the cents frequency modulation.
    pub fn set_cents(&mut self, cents: f32) {
        if self.freq_data.cents != cents {
            self.freq_data.cents = cents;
            self.changed = true;
        }
    }

    /// Set the octave frequency modulation.
    pub fn set_octave(&mut self, octave: f32) {
        if self.freq_data.octave != octave {
            self.freq_data.octave = octave;
            self.changed = true;
        }
    }

    /// Set the oscillator sample rate.
    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        if sample_rate != self.sample_rate {
            self.sample_rate = sample_rate;
            self.nyquist = 0.5 * self.sample_rate;
            self.changed = true;
        }
    }

    /// Set the semitone frequency modulation.
    pub fn set_semitones(&mut self, semitones: f32) {
        if self.freq_data.semitones != semitones {
            self.freq_data.semitones = semitones;
            self.changed = true;
        }
    }

    /// Set the detune frequency modulation.
    pub fn set_detune(&mut self, detune: f32) {
        if self.freq_data.detune != detune {
            self.freq_data.detune = detune;
            self.changed = true;
        }
    }

    /// Set the pitch-bend frequency modulation.
    pub fn set_pitch_bend(&mut self, pitch_bend: f32) {
        if self.freq_data.pitch_bend != pitch_bend {
            self.freq_data.pitch_bend = pitch_bend;
            self.changed = true;
        }
    }

    /// Set the frequency scale modulation.
    pub fn set_freq_scale(&mut self, freq_scale: f32) {
        if self.freq_data.scale != freq_scale {
            self.freq_data.scale = freq_scale;
            self.changed = true;
        }
    }

    /// Recompute the effective frequency and phase increment.
    pub fn update(&mut self) {
        if let Some(handle) = self.mod_matrix.clone() {
            let matrix = handle.borrow();
            if let Some(value) =
                matrix.get_destination_value(self.voice_id, &self.mod_frequency_dest)
            {
                self.freq_data.modulation = value;
                self.changed = true;
            }
            if let Some(value) =
                matrix.get_destination_value(self.voice_id, &self.mod_pulse_width_dest)
            {
                self.pulse_width_mod = value;
                self.changed = true;
            }
        }
        if self.changed {
            self.changed = false;
            let freq_mod_sum = self.freq_data.modulation
                + self.freq_data.external_mod
                + self.freq_data.detune
                + self.freq_data.pitch_bend
                + 12.0 * self.freq_data.octave
                + self.freq_data.semitones
                + 0.01 * self.freq_data.cents;
            let pulse_width_sum = self.pulse_width_base + self.pulse_width_mod;
            self.pulse_width = dsp::clamp(pulse_width_sum, 0.02, 0.98);
            self.freq =
                self.base_freq * self.freq_data.scale * dsp::get_frequency_multiplier(freq_mod_sum);
            self.freq = dsp::clamp(self.freq, -self.nyquist, self.nyquist);
            self.phase_inc = self.freq / self.sample_rate;
        }
    }

    /// Set the base pulse width.
    pub fn set_pulse_width(&mut self, pulse_width: f32) {
        if pulse_width != self.pulse_width_base {
            self.pulse_width_base = dsp::clamp(pulse_width, 0.0, 1.0);
            self.changed = true;
        }
    }

    /// Reset the oscillator phase.
    pub fn reset_phase(&mut self) {
        self.phase = 0.0;
    }

    /// Reset phase, gain modulation and frequency modulation state.
    pub fn reset(&mut self) {
        self.phase = 0.0;
        self.external_gain_mod = 1.0;
        self.pulse_width_mod = 0.0;
        self.freq_data.pitch_bend = 0.0;
        self.freq_data.modulation = 0.0;
        self.freq_data.external_mod = 0.0;
        self.freq_data.detune = 0.0;
        self.changed = true;
    }

    /// Set the linear output gain.
    pub fn set_gain(&mut self, gain: f32) {
        self.gain = gain;
    }

    /// Set the external gain modulation.
    pub fn set_gain_mod(&mut self, gain_mod: f32) {
        self.external_gain_mod = gain_mod;
    }

    /// Return the base frequency.
    pub fn get_frequency(&self) -> f32 {
        self.base_freq
    }

    /// Return the linear output gain.
    pub fn get_gain(&self) -> f32 {
        self.gain
    }

    /// Return whether the oscillator is playing.
    pub fn is_playing(&self) -> bool {
        self.is_playing
    }

    /// Return whether the oscillator is synced to a leader.
    pub fn is_sync(&self) -> bool {
        self.is_sync
    }

    /// Set whether the oscillator should sync to a leader.
    pub fn set_sync(&mut self, is_sync: bool) {
        self.is_sync = is_sync;
    }

    /// Advance the oscillator phase by one sample.
    pub(crate) fn update_phase(&mut self) {
        self.phase += self.phase_inc;
    }

    /// Wrap the phase when it crosses the unit interval.
    pub(crate) fn wrap_phase(&mut self) -> bool {
        let mut result = false;
        if self.phase_inc > 0.0 && self.phase >= 1.0 {
            self.phase %= 1.0;
            result = true;
        } else if self.phase_inc < 0.0 && self.phase <= 0.0 {
            self.phase = self.phase % 1.0 + 1.0;
            result = true;
        }
        result
    }

    /// Return the current phase.
    pub(crate) fn get_phase(&self) -> f32 {
        self.phase
    }
}

/// The pitched oscillator waveform shapes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EOsc {
    Sine,
    Saw,
    Triangle,
    Square,
    Noise,
}

/// A pitched oscillator with anti-aliased waveform generation.
pub struct FOsc {
    base: IOscBase,
    triangle_sign: f32,
    dpw_z1: f32,
    pulse_width_lerped: FExponentialEase,
    osc_type: EOsc,
    noise: FWhiteNoise,
}

impl Default for FOsc {
    /// Create a sine oscillator with default base state.
    fn default() -> Self {
        Self {
            base: IOscBase::new(),
            triangle_sign: -1.0,
            dpw_z1: 0.0,
            pulse_width_lerped: FExponentialEase::new(0.5, 0.001, dsp::KINDA_SMALL_NUMBER),
            osc_type: EOsc::Sine,
            noise: FWhiteNoise::default(),
        }
    }
}

impl FOsc {
    /// Create a sine oscillator with default base state.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initialize the oscillator and modulation matrix.
    pub fn init(
        &mut self,
        sample_rate: f32,
        voice_id: usize,
        mod_matrix: Option<FModulationMatrixHandle>,
        mod_matrix_stage: i32,
    ) -> Result<(), String> {
        self.base
            .init(sample_rate, voice_id, mod_matrix, mod_matrix_stage)
    }

    /// Start the oscillator from a reset state.
    pub fn start(&mut self) {
        self.reset();
        self.base.is_playing = true;
        self.update();
    }

    /// Stop the oscillator.
    pub fn stop(&mut self) {
        self.base.is_playing = false;
    }

    /// Reset the oscillator phase and waveform history.
    pub fn reset(&mut self) {
        self.base.reset();
        if self.osc_type == EOsc::Saw || self.osc_type == EOsc::Triangle {
            self.base.phase = 0.5;
        }
        self.triangle_sign = -1.0;
        self.dpw_z1 = 0.0;
    }

    /// Recompute oscillator coefficients and lerp targets.
    pub fn update(&mut self) {
        self.base.update();
        self.pulse_width_lerped
            .set_value(self.base.pulse_width, false);
    }

    /// Generate the next oscillator sample.
    pub fn generate(&mut self, _aux_output: Option<&mut f32>) -> f32 {
        if !self.base.is_playing {
            return 0.0;
        }
        let wrapped = self.base.wrap_phase();
        let mut output: f32;
        match self.osc_type {
            EOsc::Sine => {
                let radians = 2.0 * dsp::PI * self.base.phase - dsp::PI;
                output = dsp::fast_sin3(-radians);
            }
            EOsc::Saw => {
                let a = dsp::fast_tanh(1.5);
                output = dsp::get_bipolar(self.base.phase);
                output = dsp::fast_tanh(1.5 * output) / a;
                output += self.poly_smooth(self.base.phase, self.base.phase_inc);
            }
            EOsc::Square => {
                let mut square_saw1 = dsp::get_bipolar(self.base.phase);
                square_saw1 += self.poly_smooth(self.base.phase, self.base.phase_inc);
                let current_pulse_width = self.pulse_width_lerped.get_next_value();
                let new_phase = if self.base.phase_inc > 0.0 {
                    let mut phase = self.base.phase + current_pulse_width;
                    if phase >= 1.0 {
                        phase -= 1.0;
                    }
                    phase
                } else {
                    let mut phase = self.base.phase - current_pulse_width;
                    if phase <= 0.0 {
                        phase += 1.0;
                    }
                    phase
                };
                let mut square_saw2 = dsp::get_bipolar(new_phase);
                square_saw2 += self.poly_smooth(new_phase, self.base.phase_inc);
                return square_saw1 - square_saw2 + 2.0 * (current_pulse_width - 0.5);
            }
            EOsc::Triangle => {
                if wrapped {
                    self.triangle_sign *= -1.0;
                }
                let saw = dsp::get_bipolar(self.base.phase);
                let saw_squared_inv_mod = (1.0 - saw * saw) * self.triangle_sign;
                let differentiated = saw_squared_inv_mod - self.dpw_z1;
                self.dpw_z1 = saw_squared_inv_mod;
                output = differentiated * self.base.sample_rate
                    / (4.0 * self.base.freq * (1.0 - self.base.phase_inc));
                self.base.update_phase();
            }
            EOsc::Noise => {
                output = self.noise.generate();
            }
        }
        self.base.update_phase();
        output * self.base.gain * self.base.external_gain_mod
    }

    /// Set the oscillator waveform type.
    pub fn set_type(&mut self, osc_type: EOsc) {
        self.osc_type = osc_type;
    }

    /// Return the oscillator waveform type.
    pub fn get_type(&self) -> EOsc {
        self.osc_type
    }

    /// Smooth the saw discontinuity with a cubic polynomial.
    fn poly_smooth(&self, in_phase: f32, in_phase_inc: f32) -> f32 {
        if in_phase > 1.0 - in_phase_inc {
            let dist = (in_phase - 1.0) / in_phase_inc;
            -dist * dist - 2.0 * dist - 1.0
        } else if in_phase < in_phase_inc {
            let dist = in_phase / in_phase_inc;
            dist * dist - 2.0 * dist + 1.0
        } else {
            0.0
        }
    }

    /// Forward the gain setter to the base oscillator.
    pub fn set_gain(&mut self, gain: f32) {
        self.base.set_gain(gain);
    }

    /// Forward the gain modulation setter to the base oscillator.
    pub fn set_gain_mod(&mut self, gain_mod: f32) {
        self.base.set_gain_mod(gain_mod);
    }

    /// Forward the base frequency setter to the base oscillator.
    pub fn set_frequency(&mut self, frequency: f32) {
        self.base.set_frequency(frequency);
    }

    /// Forward the frequency modulation setter to the base oscillator.
    pub fn set_frequency_mod(&mut self, freq_mod: f32) {
        self.base.set_frequency_mod(freq_mod);
    }
}
