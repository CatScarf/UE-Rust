use std::collections::VecDeque;

/// An all-pass filter with a long integer delay for reverb applications.
pub struct FLongDelayAPF {
    g: f32,
    delay_line: VecDeque<f32>,
}

impl FLongDelayAPF {
    /// Create a long-delay all-pass filter with a fixed delay in samples.
    pub fn new(g: f32, num_delay_samples: i32, max_num_internal_buffer_samples: i32) -> Self {
        let num_delay_samples = num_delay_samples.max(0) as usize;
        let mut internal = max_num_internal_buffer_samples.min(num_delay_samples as i32);
        internal -= internal % 4;
        debug_assert!(internal > 1, "Invalid internal buffer length");
        Self {
            g,
            delay_line: VecDeque::from(vec![0.0; num_delay_samples]),
        }
    }

    /// Set the all-pass feedback/feedforward gain.
    pub fn set_g(&mut self, g: f32) {
        self.g = g;
    }

    /// Reset the delay line to zeros.
    pub fn reset(&mut self) {
        for value in &mut self.delay_line {
            *value = 0.0;
        }
    }

    /// Process one sample and update the delay line with the filter state.
    fn process_sample(&mut self, input: f32, out_delay: &mut f32) -> f32 {
        let in_delay = self.delay_line.front().copied().unwrap_or(0.0);
        let w = input + self.g * in_delay;
        let y = -self.g * w + in_delay;
        *out_delay = w;
        self.delay_line.pop_front();
        if !self.delay_line.is_empty() || self.delay_line.capacity() > 0 {
            self.delay_line.push_back(w);
        }
        y
    }

    /// Process input samples into an output buffer.
    pub fn process_audio(&mut self, in_samples: &[f32], out_samples: &mut [f32]) {
        let mut delay_sample = 0.0;
        for (index, input) in in_samples.iter().enumerate() {
            out_samples[index] = self.process_sample(*input, &mut delay_sample);
        }
    }

    /// Process input samples in place.
    pub fn process_audio_in_place(&mut self, samples: &mut [f32]) {
        let mut delay_sample = 0.0;
        for sample in samples.iter_mut() {
            let input = *sample;
            *sample = self.process_sample(input, &mut delay_sample);
        }
    }

    /// Process input samples into output and delay-line output buffers.
    pub fn process_audio_with_delay(
        &mut self,
        in_samples: &[f32],
        out_samples: &mut [f32],
        out_delay_samples: &mut [f32],
    ) {
        for (index, input) in in_samples.iter().enumerate() {
            out_samples[index] = self.process_sample(*input, &mut out_delay_samples[index]);
        }
    }
}
