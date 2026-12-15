use crate::dsp;

/// Foldback distortion effect.
#[derive(Clone, Debug)]
pub struct FFoldbackDistortion {
    threshold: f32,
    threshold2: f32,
    threshold4: f32,
    input_gain: f32,
    output_gain: f32,
    num_channels: usize,
}

impl Default for FFoldbackDistortion {
    /// Create a foldback distortion with a linear threshold of 0.5.
    fn default() -> Self {
        let threshold = 0.5f32;
        Self {
            threshold,
            threshold2: 2.0 * threshold,
            threshold4: 4.0 * threshold,
            input_gain: 1.0,
            output_gain: 1.0,
            num_channels: 0,
        }
    }
}

impl FFoldbackDistortion {
    /// Create a foldback distortion with default settings.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initialize the channel count.
    pub fn init(&mut self, _sample_rate: f32, num_channels: usize) {
        self.num_channels = num_channels;
    }

    /// Set the foldback threshold in decibels.
    pub fn set_threshold_db(&mut self, threshold_db: f32) {
        self.threshold = dsp::convert_to_linear(threshold_db);
        self.threshold2 = 2.0 * self.threshold;
        self.threshold4 = 4.0 * self.threshold;
    }

    /// Set the input gain in decibels.
    pub fn set_input_gain_db(&mut self, input_gain_db: f32) {
        self.input_gain = dsp::convert_to_linear(input_gain_db);
    }

    /// Set the output gain in decibels.
    pub fn set_output_gain_db(&mut self, output_gain_db: f32) {
        self.output_gain = dsp::convert_to_linear(output_gain_db);
    }

    /// Process one audio sample through the foldback formula.
    pub fn process_audio_sample(&self, in_sample: f32) -> f32 {
        let sample = self.input_gain * in_sample;
        let out_sample = if sample > self.threshold || sample < -self.threshold {
            (((sample - self.threshold) % self.threshold4).abs() - self.threshold2).abs()
                - self.threshold
        } else {
            sample
        };
        out_sample * self.output_gain
    }

    /// Process one interleaved frame.
    pub fn process_audio_frame(&self, in_frame: &[f32], out_frame: &mut [f32]) {
        for channel in 0..self.num_channels.min(out_frame.len()) {
            let input = in_frame.get(channel).copied().unwrap_or(0.0);
            if let Some(output) = out_frame.get_mut(channel) {
                *output = self.process_audio_sample(input);
            }
        }
    }

    /// Process an interleaved buffer.
    pub fn process_audio(&self, in_buffer: &[f32], out_buffer: &mut [f32]) {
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
