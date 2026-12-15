use crate::dsp;
use std::f32::consts::PI;
use std::sync::OnceLock;

const SINE_WAVE_TABLE_SIZE: usize = 4096;

/// Return the shared 4096-sample sine wave table.
pub fn get_wave_table() -> &'static [f32] {
    static TABLE: OnceLock<Vec<f32>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = Vec::with_capacity(SINE_WAVE_TABLE_SIZE);
        for index in 0..SINE_WAVE_TABLE_SIZE {
            let phase = index as f32 / SINE_WAVE_TABLE_SIZE as f32;
            table.push((phase * 2.0 * PI).sin());
        }
        table
    })
}

/// Linear-interpolated sine wave table oscillator.
pub struct FSineWaveTableOsc {
    wave_table_buffer: &'static [f32],
    frequency_hz: f32,
    sample_rate: f32,
    read_index: f32,
    phase_increment: f32,
    initial_phase: f32,
    instantaneous_phase: f32,
}

impl Default for FSineWaveTableOsc {
    /// Create a 440 Hz table oscillator at 48 kHz.
    fn default() -> Self {
        let mut oscillator = Self {
            wave_table_buffer: get_wave_table(),
            frequency_hz: 440.0,
            sample_rate: 48000.0,
            read_index: 0.0,
            phase_increment: 0.0,
            initial_phase: 0.0,
            instantaneous_phase: 0.0,
        };
        oscillator.set_frequency_hz(440.0);
        oscillator
    }
}

impl FSineWaveTableOsc {
    /// Create a 440 Hz table oscillator at 48 kHz.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initialize the oscillator sample rate, frequency and phase.
    pub fn init(&mut self, in_sample_rate: f32, in_frequency_hz: f32, in_phase: f32) {
        self.sample_rate = in_sample_rate.max(0.0);
        self.frequency_hz = in_frequency_hz.max(0.0);
        self.initial_phase = in_phase.clamp(0.0, 1.0);
        self.instantaneous_phase = self.initial_phase;
        self.reset();
        self.update_phase_increment();
    }

    /// Set the sample rate and update the phase increment.
    pub fn set_sample_rate(&mut self, in_sample_rate: f32) {
        self.sample_rate = in_sample_rate.max(0.0);
        self.update_phase_increment();
    }

    /// Reset the read index to the initial phase.
    pub fn reset(&mut self) {
        let table_len = self.wave_table_buffer.len() as f32;
        self.read_index = self.initial_phase * table_len;
        while self.read_index >= table_len {
            self.read_index -= table_len;
        }
    }

    /// Set the frequency and update the phase increment.
    pub fn set_frequency_hz(&mut self, in_frequency_hz: f32) {
        self.frequency_hz = in_frequency_hz.max(0.0);
        self.update_phase_increment();
    }

    /// Return the current frequency in hertz.
    pub fn get_frequency_hz(&self) -> f32 {
        self.frequency_hz
    }

    /// Set the target phase, interpolating over the next generated block.
    pub fn set_phase(&mut self, in_phase: f32) {
        let clamped_in_phase = in_phase.clamp(0.0, 1.0);
        if !dsp::is_nearly_equal(clamped_in_phase, self.initial_phase) {
            let phase_diff = clamped_in_phase - self.initial_phase;
            self.instantaneous_phase = clamped_in_phase;
            let table_len = self.wave_table_buffer.len() as f32;
            self.read_index += phase_diff * table_len;
            while self.read_index >= table_len {
                self.read_index -= table_len;
            }
            while self.read_index < 0.0 {
                self.read_index += table_len;
            }
        }
    }

    /// Update the table phase increment from frequency and sample rate.
    fn update_phase_increment(&mut self) {
        if self.sample_rate > 0.0 {
            self.phase_increment =
                self.wave_table_buffer.len() as f32 * self.frequency_hz / self.sample_rate;
        }
    }

    /// Generate a block of interpolated samples.
    pub fn generate(&mut self, out_buffer: &mut [f32], num_samples: i32) {
        if num_samples <= 0 {
            return;
        }
        let count = (num_samples as usize).min(out_buffer.len());
        let half_num_samples = ((num_samples / 2) as f32).max(1.0);
        let mut phase_shift_triangle_peak = 0.0f32;
        let interpolate_phase = !dsp::is_nearly_equal(self.initial_phase, self.instantaneous_phase);
        if interpolate_phase {
            let phase_diff = self.instantaneous_phase - self.initial_phase;
            phase_shift_triangle_peak = phase_diff * 2.0 / num_samples as f32;
            self.initial_phase = self.instantaneous_phase;
        }
        let table_len = self.wave_table_buffer.len();
        for (sample_index, output) in out_buffer[..count].iter_mut().enumerate() {
            let read_index_prev = (self.read_index as i32).clamp(0, table_len as i32 - 1) as usize;
            let alpha = (self.read_index - read_index_prev as f32).clamp(0.0, 1.0);
            let read_index_next = (read_index_prev + 1) % table_len;
            let previous = self.wave_table_buffer[read_index_prev];
            let next = self.wave_table_buffer[read_index_next];
            *output = previous + (next - previous) * alpha;
            if interpolate_phase {
                let block_fraction = sample_index as f32;
                let phase_shift = phase_shift_triangle_peak
                    * ((1.0 - block_fraction / half_num_samples).abs() - 1.0).abs();
                self.read_index += self.phase_increment + phase_shift;
            } else {
                self.read_index += self.phase_increment;
            }
            while self.read_index >= table_len as f32 {
                self.read_index -= table_len as f32;
            }
        }
    }
}
