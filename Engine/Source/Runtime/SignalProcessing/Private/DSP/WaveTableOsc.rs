use crate::dsp;

/// The available wavetable oscillator shapes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EWaveTable {
    None,
    SineWaveTable,
    SawWaveTable,
    TriangleWaveTable,
    SquareWaveTable,
    BandLimitedSawWaveTable,
    BandLimitedTriangleWaveTable,
    BandLimitedSquareWaveTable,
    Custom,
}

/// A wavetable oscillator that interpolates between table samples.
pub struct FWaveTableOsc {
    wave_table_buffer: Vec<f32>,
    frequency_hz: f32,
    sample_rate: f32,
    normal_phase_read_index: f32,
    quad_phase_read_index: f32,
    phase_increment: f32,
    output_scale: f32,
    output_add: f32,
    wave_table_type: EWaveTable,
}

impl Default for FWaveTableOsc {
    /// Create an empty 440 Hz oscillator.
    fn default() -> Self {
        Self {
            wave_table_buffer: Vec::new(),
            frequency_hz: 440.0,
            sample_rate: 44100.0,
            normal_phase_read_index: 0.0,
            quad_phase_read_index: 0.0,
            phase_increment: 0.0,
            output_scale: 1.0,
            output_add: 0.0,
            wave_table_type: EWaveTable::None,
        }
    }
}

impl FWaveTableOsc {
    /// Create an empty 440 Hz oscillator.
    pub fn new() -> Self {
        let mut oscillator = Self::default();
        oscillator.set_frequency_hz(oscillator.frequency_hz);
        oscillator
    }

    /// Initialize the oscillator sample rate and frequency.
    pub fn init(&mut self, sample_rate: f32, frequency_hz: f32) {
        self.sample_rate = sample_rate;
        self.frequency_hz = frequency_hz;
        self.reset();
        self.update_frequency();
    }

    /// Change the oscillator sample rate.
    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        self.update_frequency();
    }

    /// Reset the normal and quadrature table read indices.
    pub fn reset(&mut self) {
        self.normal_phase_read_index = 0.0;
        self.quad_phase_read_index = 0.25 * self.wave_table_buffer.len() as f32;
    }

    /// Set the output scale and offset applied after interpolation.
    pub fn set_scale_add(&mut self, scale: f32, add: f32) {
        self.output_scale = scale;
        self.output_add = add;
    }

    /// Return the oscillator's wavetable shape.
    pub fn get_type(&self) -> EWaveTable {
        self.wave_table_type
    }

    /// Change the oscillator frequency in hertz.
    pub fn set_frequency_hz(&mut self, frequency_hz: f32) {
        self.frequency_hz = frequency_hz;
        self.update_frequency();
    }

    /// Return the oscillator frequency in hertz.
    pub fn get_frequency_hz(&self) -> f32 {
        self.frequency_hz
    }

    /// Borrow the oscillator's wavetable.
    pub fn get_table(&self) -> &[f32] {
        &self.wave_table_buffer
    }

    /// Mutably borrow the oscillator's wavetable.
    pub fn get_table_mut(&mut self) -> &mut Vec<f32> {
        &mut self.wave_table_buffer
    }

    /// Generate one normal-phase and optional quadrature-phase sample.
    pub fn generate(
        &mut self,
        output_normal_phase: Option<&mut f32>,
        output_quad_phase: Option<&mut f32>,
    ) {
        let table_len = self.wave_table_buffer.len();
        if table_len == 0 {
            return;
        }
        let norm_phase_read_index_prev = self.normal_phase_read_index as i32 as usize;
        let alpha = self.normal_phase_read_index - norm_phase_read_index_prev as f32;
        if let Some(output) = output_normal_phase {
            let next = (norm_phase_read_index_prev + 1) % table_len;
            let value = dsp::lerp(
                self.wave_table_buffer[norm_phase_read_index_prev],
                self.wave_table_buffer[next],
                alpha,
            );
            *output = value * self.output_scale + self.output_add;
        }
        if let Some(output) = output_quad_phase {
            let quad_prev = self.quad_phase_read_index as i32 as usize;
            let quad_next = (quad_prev + 1) % table_len;
            let value = dsp::lerp(
                self.wave_table_buffer[quad_prev],
                self.wave_table_buffer[quad_next],
                alpha,
            );
            *output = value * self.output_scale + self.output_add;
        }
        self.normal_phase_read_index += self.phase_increment;
        self.quad_phase_read_index += self.phase_increment;
        while self.normal_phase_read_index >= table_len as f32 {
            self.normal_phase_read_index -= table_len as f32;
        }
        while self.quad_phase_read_index >= table_len as f32 {
            self.quad_phase_read_index -= table_len as f32;
        }
    }

    /// Recompute the phase increment from the frequency and table length.
    fn update_frequency(&mut self) {
        self.phase_increment =
            self.wave_table_buffer.len() as f32 * self.frequency_hz / self.sample_rate;
    }

    /// Build one standard wavetable oscillator shape.
    pub fn create_wave_table(wave_table_type: EWaveTable, wave_table_size: i32) -> Option<Self> {
        if wave_table_type == EWaveTable::None || wave_table_size <= 0 {
            return None;
        }
        let size = wave_table_size as usize;
        let mut oscillator = Self {
            wave_table_buffer: vec![0.0; size],
            wave_table_type,
            ..Self::default()
        };
        oscillator.reset();
        match wave_table_type {
            EWaveTable::SineWaveTable => {
                for (index, value) in oscillator.wave_table_buffer.iter_mut().enumerate() {
                    *value = (2.0 * dsp::PI * index as f32 / size as f32).sin();
                }
            }
            EWaveTable::SawWaveTable => {
                let half = size / 2;
                let slope = 1.0 / half as f32;
                for (index, value) in oscillator.wave_table_buffer.iter_mut().enumerate() {
                    *value = if index < half {
                        slope * index as f32
                    } else {
                        let offset = index as isize - half as isize - 1;
                        slope * offset as f32 - 1.0
                    };
                }
            }
            EWaveTable::TriangleWaveTable => {
                let quarter = size / 4;
                let half = size / 2;
                let three_quarter = 3 * size / 4;
                let slope_up = 1.0 / quarter as f32;
                let slope_down = -2.0 / half as f32;
                for (index, value) in oscillator.wave_table_buffer.iter_mut().enumerate() {
                    *value = if index < quarter {
                        slope_up * index as f32 - 1.0
                    } else if index < three_quarter {
                        slope_down * (index - quarter) as f32 + 1.0
                    } else {
                        slope_up * (index - three_quarter) as f32 - 1.0
                    };
                }
            }
            EWaveTable::SquareWaveTable => {
                let half = size / 2;
                for (index, value) in oscillator.wave_table_buffer.iter_mut().enumerate() {
                    *value = if index < half { 1.0 } else { -1.0 };
                }
            }
            EWaveTable::BandLimitedSawWaveTable => {
                let mut max_sample: f32 = 0.0;
                for (index, value) in oscillator.wave_table_buffer.iter_mut().enumerate() {
                    let mut sample = 0.0;
                    for g in 1..=6 {
                        let sign = if (g + 1) % 2 == 0 { 1.0 } else { -1.0 };
                        sample += sign
                            * (1.0 / g as f32)
                            * (2.0 * dsp::PI * index as f32 * g as f32 / size as f32).sin();
                    }
                    *value = sample;
                    if sample > max_sample {
                        max_sample = sample;
                    }
                }
                for value in &mut oscillator.wave_table_buffer {
                    *value /= max_sample;
                }
            }
            EWaveTable::BandLimitedTriangleWaveTable => {
                let mut max_sample: f32 = 0.0;
                for (index, value) in oscillator.wave_table_buffer.iter_mut().enumerate() {
                    let mut sample = 0.0;
                    for g in 1..=6 {
                        let g_f32 = g as f32;
                        let sign = if g % 2 == 0 { 1.0 } else { -1.0 };
                        let harmonic = 2.0 * g_f32 + 1.0;
                        sample += sign
                            * (1.0 / (harmonic * harmonic))
                            * (2.0 * dsp::PI * harmonic * index as f32 / size as f32).sin();
                    }
                    *value = sample;
                    if sample > max_sample {
                        max_sample = sample;
                    }
                }
                for value in &mut oscillator.wave_table_buffer {
                    *value /= max_sample;
                }
            }
            EWaveTable::BandLimitedSquareWaveTable => {
                let mut max_sample: f32 = 0.0;
                for (index, value) in oscillator.wave_table_buffer.iter_mut().enumerate() {
                    let mut sample = 0.0;
                    for g in 1..=6 {
                        sample += (1.0 / g as f32)
                            * (2.0 * dsp::PI * index as f32 * g as f32 / size as f32).sin();
                    }
                    *value = sample;
                    if sample > max_sample {
                        max_sample = sample;
                    }
                }
                for value in &mut oscillator.wave_table_buffer {
                    *value /= max_sample;
                }
            }
            EWaveTable::Custom | EWaveTable::None => {}
        }
        Some(oscillator)
    }
}
