use std::collections::VecDeque;

/// Delay-line lengths for a four-channel feedback delay network.
#[derive(Clone, Copy, Default)]
pub struct FFDNDelaySettings {
    pub apf0_delay_num_samples: i32,
    pub apf1_delay_num_samples: i32,
    pub apf2_delay_num_samples: i32,
    pub apf3_delay_num_samples: i32,
}

impl FFDNDelaySettings {
    /// Return the default delay line lengths for the left channel.
    pub fn default_left_delays(sample_rate: f32) -> Self {
        Self {
            apf0_delay_num_samples: delay_samples(sample_rate, 5.0 * 142.0),
            apf1_delay_num_samples: delay_samples(sample_rate, 5.0 * 107.0),
            apf2_delay_num_samples: delay_samples(sample_rate, 5.0 * 379.0),
            apf3_delay_num_samples: delay_samples(sample_rate, 5.0 * 277.0),
        }
    }

    /// Return the default delay line lengths for the right channel.
    pub fn default_right_delays(sample_rate: f32) -> Self {
        Self {
            apf0_delay_num_samples: delay_samples(sample_rate, 5.0 * 279.0),
            apf1_delay_num_samples: delay_samples(sample_rate, 5.0 * 137.0),
            apf2_delay_num_samples: delay_samples(sample_rate, 5.0 * 213.0),
            apf3_delay_num_samples: delay_samples(sample_rate, 5.0 * 327.0),
        }
    }
}

/// Convert a Dattorro preset delay value into samples at a sample rate.
fn delay_samples(sample_rate: f32, preset_value: f32) -> i32 {
    (sample_rate / 29761.0 * preset_value) as i32
}

/// Coefficients for the all-pass, low-pass and feedback paths of an FDN.
#[derive(Clone, Copy, Default)]
pub struct FFDNCoefficients {
    pub input_scale: f32,
    pub apfg: [f32; 4],
    pub lpfa: [f32; 4],
    pub lpfb: [f32; 4],
    pub feedback: f32,
}

/// A four-channel feedback delay network used for artificial reverberation.
pub struct FFeedbackDelayNetwork {
    settings: FFDNDelaySettings,
    num_internal_buffer_samples: i32,
    coefficients: FFDNCoefficients,
    lpf_z: [f32; 4],
    fmo: [f32; 4],
    delay_lines: [VecDeque<f32>; 4],
}

impl FFeedbackDelayNetwork {
    /// Create an FDN with the requested internal block size and delay lengths.
    pub fn new(max_num_internal_buffer_samples: i32, settings: FFDNDelaySettings) -> Self {
        let mut internal = settings
            .apf0_delay_num_samples
            .min(settings.apf1_delay_num_samples)
            .min(settings.apf2_delay_num_samples)
            .min(settings.apf3_delay_num_samples);
        internal = internal.min(max_num_internal_buffer_samples);
        internal -= internal % 4;
        if internal <= 0 {
            internal = 1;
        }
        let lengths = [
            settings.apf0_delay_num_samples.max(0) as usize,
            settings.apf1_delay_num_samples.max(0) as usize,
            settings.apf2_delay_num_samples.max(0) as usize,
            settings.apf3_delay_num_samples.max(0) as usize,
        ];
        Self {
            settings,
            num_internal_buffer_samples: internal,
            coefficients: FFDNCoefficients::default(),
            lpf_z: [0.0; 4],
            fmo: [0.0; 4],
            delay_lines: std::array::from_fn(|index| VecDeque::from(vec![0.0; lengths[index]])),
        }
    }

    /// Install filter and feedback coefficients.
    pub fn set_coefficients(&mut self, coefficients: FFDNCoefficients) {
        self.coefficients = coefficients;
    }

    /// Return the internal processing block size in samples.
    pub fn get_num_internal_buffer_samples(&self) -> i32 {
        self.num_internal_buffer_samples
    }

    /// Process input samples through the feedback delay network.
    pub fn process_audio(&mut self, in_samples: &[f32], out_samples: &mut [f32]) {
        for (sample_index, input) in in_samples.iter().enumerate() {
            let mut delay_out = [0.0f32; 4];
            for (index, queue) in self.delay_lines.iter().enumerate() {
                delay_out[index] = queue.front().copied().unwrap_or(0.0);
            }
            let scaled_input = self.coefficients.input_scale * *input;
            let mut delay_input = [0.0f32; 4];
            for index in 0..4 {
                delay_input[index] = (scaled_input + self.fmo[index])
                    + (self.coefficients.apfg[index] * delay_out[index]);
            }
            let mut output = 0.0f32;
            for index in 0..4 {
                let all_pass_out =
                    (delay_input[index] * -self.coefficients.apfg[index]) + delay_out[index];
                self.lpf_z[index] = (all_pass_out * self.coefficients.lpfa[index])
                    + (self.lpf_z[index] * self.coefficients.lpfb[index]);
                output += self.lpf_z[index];
            }
            out_samples[sample_index] = output;
            self.fmo[0] = self.coefficients.feedback * (-self.lpf_z[1] + self.lpf_z[2]);
            self.fmo[1] = self.coefficients.feedback * (self.lpf_z[0] + self.lpf_z[3]);
            self.fmo[2] = self.coefficients.feedback * (self.lpf_z[0] - self.lpf_z[3]);
            self.fmo[3] = self.coefficients.feedback * (-self.lpf_z[1] - self.lpf_z[2]);
            for (index, queue) in self.delay_lines.iter_mut().enumerate() {
                queue.push_back(delay_input[index]);
                let max_len = match index {
                    0 => self.settings.apf0_delay_num_samples,
                    1 => self.settings.apf1_delay_num_samples,
                    2 => self.settings.apf2_delay_num_samples,
                    _ => self.settings.apf3_delay_num_samples,
                }
                .max(0) as usize;
                while queue.len() > max_len {
                    queue.pop_front();
                }
            }
        }
    }

    /// Clear delay lines and filter memory to silence.
    pub fn flush_audio(&mut self) {
        self.lpf_z = [0.0; 4];
        self.fmo = [0.0; 4];
        let lengths = [
            self.settings.apf0_delay_num_samples.max(0) as usize,
            self.settings.apf1_delay_num_samples.max(0) as usize,
            self.settings.apf2_delay_num_samples.max(0) as usize,
            self.settings.apf3_delay_num_samples.max(0) as usize,
        ];
        for (index, queue) in self.delay_lines.iter_mut().enumerate() {
            queue.clear();
            queue.resize(lengths[index], 0.0);
        }
    }
}
