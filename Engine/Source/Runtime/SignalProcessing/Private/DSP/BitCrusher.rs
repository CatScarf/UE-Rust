const MAX_BIT_DEPTH: f32 = 32.0;

/// Bit-depth and sample-rate reduction effect.
#[derive(Clone, Debug)]
pub struct FBitCrusher {
    sample_rate: f32,
    bit_depth: f32,
    bit_delta: f32,
    reciprocal_bit_delta: f32,
    phase: f32,
    phase_delta: f32,
    last_output: [f32; 2],
    num_channels: usize,
}

impl Default for FBitCrusher {
    /// Create a 16-bit crusher with unity phase advance.
    fn default() -> Self {
        let bit_depth = 16.0f32;
        let bit_delta = 1.0 / 2.0f32.powf(bit_depth);
        Self {
            sample_rate: 0.0,
            bit_depth,
            bit_delta,
            reciprocal_bit_delta: 1.0 / bit_delta,
            phase: 1.0,
            phase_delta: 1.0,
            last_output: [0.0; 2],
            num_channels: 0,
        }
    }
}

impl FBitCrusher {
    /// Create a 16-bit crusher with default sample-rate phase.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initialize the crusher for a sample rate and channel count.
    pub fn init(&mut self, sample_rate: f32, num_channels: usize) {
        self.sample_rate = sample_rate;
        self.phase = 1.0;
        self.num_channels = num_channels;
    }

    /// Set the sample-rate reduction frequency.
    pub fn set_sample_rate_crush(&mut self, frequency: f32) {
        let frequency = frequency.clamp(1.0, self.sample_rate.max(1.0));
        self.phase_delta = frequency / self.sample_rate.max(1.0);
    }

    /// Set the bit depth reduction amount.
    pub fn set_bit_depth_crush(&mut self, bit_depth: f32) {
        self.bit_depth = bit_depth.clamp(1.0, MAX_BIT_DEPTH);
        self.bit_delta = 1.0 / 2.0f32.powf(self.bit_depth);
        self.reciprocal_bit_delta = 1.0 / self.bit_delta;
    }

    /// Return the maximum supported bit depth.
    pub fn get_max_bit_depth() -> f32 {
        MAX_BIT_DEPTH
    }

    /// Return the current bit depth.
    pub fn get_bit_depth(&self) -> f32 {
        self.bit_depth
    }

    /// Process one interleaved frame.
    pub fn process_audio_frame(&mut self, in_frame: &[f32], out_frame: &mut [f32]) {
        self.phase += self.phase_delta;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
            for (channel, slot) in self
                .last_output
                .iter_mut()
                .enumerate()
                .take(self.num_channels)
            {
                let input = in_frame.get(channel).copied().unwrap_or(0.0);
                *slot = self.bit_delta * (input * self.reciprocal_bit_delta + 0.5).floor();
            }
        }
        for (output, value) in out_frame
            .iter_mut()
            .zip(self.last_output.iter().copied())
            .take(self.num_channels)
        {
            *output = value;
        }
    }

    /// Process an interleaved buffer.
    pub fn process_audio(&mut self, in_buffer: &[f32], out_buffer: &mut [f32]) {
        if self.num_channels == 0 {
            return;
        }
        for sample_index in (0..in_buffer.len()).step_by(self.num_channels) {
            let input_end = (sample_index + self.num_channels).min(in_buffer.len());
            let output_end = (sample_index + self.num_channels).min(out_buffer.len());
            if output_end < input_end {
                break;
            }
            self.process_audio_frame(
                &in_buffer[sample_index..input_end],
                &mut out_buffer[sample_index..output_end],
            );
        }
    }
}
