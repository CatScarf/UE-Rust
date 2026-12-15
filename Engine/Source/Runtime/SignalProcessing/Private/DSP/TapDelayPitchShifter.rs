use crate::delay::FDelay;
use crate::dsp::{self, FExponentialEase};

/// Reads doppler-shifted taps from a shared audio delay line.
pub struct FTapDelayPitchShifter {
    sample_rate: f32,
    current_delay_length: FExponentialEase,
    current_target_delay_length: f32,
    current_pitch_shift: f32,
    current_pitch_shift_ratio: f32,
    phasor_phase: f32,
    phasor_phase_increment: f32,
}

impl Default for FTapDelayPitchShifter {
    /// Create an uninitialized pitch shifter.
    fn default() -> Self {
        Self {
            sample_rate: 0.0,
            current_delay_length: FExponentialEase::new(0.0, 0.001, 0.0001),
            current_target_delay_length: 0.0,
            current_pitch_shift: 0.0,
            current_pitch_shift_ratio: 1.0,
            phasor_phase: 0.0,
            phasor_phase_increment: 0.0,
        }
    }
}

impl FTapDelayPitchShifter {
    /// Maximum supported delay line length in milliseconds.
    pub const MAX_DELAY_LENGTH: f32 = 100.0;

    /// Minimum supported delay line length in milliseconds.
    pub const MIN_DELAY_LENGTH: f32 = 10.0;

    /// Maximum absolute pitch shift in octaves.
    pub const MAX_ABS_PITCH_SHIFT_IN_OCTAVES: f32 = 6.0;

    /// Create an uninitialized pitch shifter.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initialize sample rate, pitch shift and delay length.
    pub fn init(&mut self, in_sample_rate: f32, in_pitch_shift: f32, in_delay_length: f32) {
        self.sample_rate = in_sample_rate;
        self.current_target_delay_length = clamp_delay_length(in_delay_length);
        self.current_delay_length
            .init(self.current_target_delay_length, 0.001);
        self.current_pitch_shift = clamp_pitch_shift(in_pitch_shift);
        self.current_pitch_shift_ratio = dsp::get_frequency_multiplier(self.current_pitch_shift);
        self.update_phasor_phase_increment();
    }

    /// Set the target internal delay length in milliseconds.
    pub fn set_delay_length(&mut self, in_delay_length: f32) {
        let new_delay_length = clamp_delay_length(in_delay_length);
        if !dsp::is_nearly_equal(new_delay_length, self.current_target_delay_length) {
            self.current_target_delay_length = in_delay_length;
            self.current_delay_length.set_value(new_delay_length, false);
            self.update_phasor_phase_increment();
        }
    }

    /// Set the pitch shift in semitones.
    pub fn set_pitch_shift(&mut self, in_pitch_scale_semitones: f32) {
        let new_pitch_shift = clamp_pitch_shift(in_pitch_scale_semitones);
        if !dsp::is_nearly_equal(new_pitch_shift, self.current_pitch_shift) {
            self.current_pitch_shift = new_pitch_shift;
            self.current_pitch_shift_ratio =
                dsp::get_frequency_multiplier(self.current_pitch_shift);
            self.update_phasor_phase_increment();
        }
    }

    /// Set the pitch shift as a sample-rate ratio.
    pub fn set_pitch_shift_ratio(&mut self, in_pitch_shift_ratio: f32) {
        if !dsp::is_nearly_equal(in_pitch_shift_ratio, self.current_pitch_shift_ratio) {
            self.current_pitch_shift_ratio = in_pitch_shift_ratio;
            self.update_phasor_phase_increment();
        }
    }

    /// Recompute the phasor increment from the current delay length and pitch ratio.
    fn update_phasor_phase_increment(&mut self) {
        if self.sample_rate <= 0.0 {
            self.phasor_phase_increment = 0.0;
            return;
        }
        let current_length_seconds_clamped =
            0.001 * self.current_delay_length.peek_current_value().max(1.0);
        let phasor_frequency =
            (1.0 - self.current_pitch_shift_ratio) / current_length_seconds_clamped;
        self.phasor_phase_increment = phasor_frequency / self.sample_rate;
    }

    /// Read one doppler-shifted sample from the supplied delay line.
    pub fn read_doppler_shifted_tap_from_delay(
        &mut self,
        in_delay_buffer: &FDelay,
        in_read_offset_milliseconds: f32,
    ) -> f32 {
        if !self.current_delay_length.is_done() {
            self.update_phasor_phase_increment();
            self.current_delay_length.get_next_value();
        }
        let phasor_phase_offset = (self.phasor_phase + 0.5) % 1.0;
        let delay_tap_read1 = in_read_offset_milliseconds
            + self.current_delay_length.peek_current_value() * self.phasor_phase;
        let delay_tap_read2 = in_read_offset_milliseconds
            + self.current_delay_length.peek_current_value() * phasor_phase_offset;
        let delay_tap_gain1 = (std::f32::consts::PI * (self.phasor_phase - 0.5)).cos();
        let delay_tap_gain2 = (std::f32::consts::PI * (phasor_phase_offset - 0.5)).cos();
        self.phasor_phase += self.phasor_phase_increment;
        self.phasor_phase = self.phasor_phase.rem_euclid(1.0);
        let sample1 = delay_tap_gain1 * in_delay_buffer.read_delay_at(delay_tap_read1);
        let sample2 = delay_tap_gain2 * in_delay_buffer.read_delay_at(delay_tap_read2);
        sample1 + sample2
    }

    /// Process a block by reading shifted taps before writing input.
    pub fn process_audio(
        &mut self,
        in_delay_buffer: &mut FDelay,
        in_audio_buffer: &[f32],
        in_num_frames: i32,
        out_audio_buffer: &mut [f32],
    ) {
        if in_num_frames <= 0 {
            return;
        }
        for (in_sample, out_sample) in in_audio_buffer
            .iter()
            .zip(out_audio_buffer.iter_mut())
            .take(in_num_frames as usize)
        {
            *out_sample = self.read_doppler_shifted_tap_from_delay(in_delay_buffer, 0.0);
            in_delay_buffer.write_delay_and_inc(*in_sample);
        }
    }
}

/// Clamp a delay length to the supported pitch shifter range.
fn clamp_delay_length(in_buffer_length: f32) -> f32 {
    in_buffer_length.clamp(
        FTapDelayPitchShifter::MIN_DELAY_LENGTH,
        FTapDelayPitchShifter::MAX_DELAY_LENGTH,
    )
}

/// Clamp a pitch shift to the supported octave range.
fn clamp_pitch_shift(in_pitch_shift: f32) -> f32 {
    let max_shift = 12.0 * FTapDelayPitchShifter::MAX_ABS_PITCH_SHIFT_IN_OCTAVES;
    in_pitch_shift.clamp(-max_shift, max_shift)
}
