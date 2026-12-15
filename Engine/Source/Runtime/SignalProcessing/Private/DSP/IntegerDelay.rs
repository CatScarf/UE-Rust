use std::collections::VecDeque;

/// An adjustable delay line restricted to integer sample counts.
pub struct FIntegerDelay {
    max_num_delay_samples: usize,
    num_delay_samples: usize,
    num_delay_line_offset_samples: usize,
    num_buffer_offset_samples: usize,
    history: VecDeque<f32>,
}

impl FIntegerDelay {
    /// Create a delay line initialized with the maximum number of leading zeros.
    pub fn new(
        max_num_delay_samples: usize,
        num_delay_samples: usize,
        _num_internal_buffer_samples: usize,
    ) -> Self {
        let mut delay = Self {
            max_num_delay_samples,
            num_delay_samples: 0,
            num_delay_line_offset_samples: 0,
            num_buffer_offset_samples: 0,
            history: VecDeque::from(vec![0.0; max_num_delay_samples]),
        };
        delay.set_delay_length_samples(num_delay_samples);
        delay
    }

    /// Set the active delay length, clamped to the maximum supported delay.
    pub fn set_delay_length_samples(&mut self, num_delay_samples: usize) {
        self.num_delay_samples = num_delay_samples.min(self.max_num_delay_samples);
        let mut offset = self.max_num_delay_samples - self.num_delay_samples;
        self.num_buffer_offset_samples = 0;
        while !offset.is_multiple_of(4) {
            offset -= 1;
            self.num_buffer_offset_samples += 1;
        }
        self.num_delay_line_offset_samples = offset;
    }

    /// Reset the delay line to its initial zero-filled state.
    pub fn reset(&mut self) {
        self.history.clear();
        self.history.resize(self.max_num_delay_samples, 0.0);
    }

    /// Return the active delay length in samples.
    pub fn get_num_delay_samples(&self) -> usize {
        self.num_delay_samples
    }

    /// Push one input sample into the history and remove the oldest sample.
    fn push_sample(&mut self, sample: f32) {
        self.history.push_back(sample);
        if self.history.len() > self.max_num_delay_samples {
            self.history.pop_front();
        }
    }

    /// Process one sample through the delay line.
    pub fn process_audio_sample(&mut self, in_sample: f32) -> f32 {
        if self.max_num_delay_samples == 0 {
            return in_sample;
        }
        let delayed = if self.num_delay_line_offset_samples >= self.max_num_delay_samples {
            in_sample
        } else {
            self.history[self.num_delay_line_offset_samples]
        };
        self.push_sample(in_sample);
        delayed
    }

    /// Process a buffer through the delay line.
    pub fn process_audio(&mut self, in_samples: &[f32], out_samples: &mut [f32]) {
        let count = in_samples.len().min(out_samples.len());
        for index in 0..count {
            let input = in_samples[index];
            let delayed = if self.max_num_delay_samples == 0 || self.num_delay_samples == 0 {
                input
            } else {
                self.history[self.max_num_delay_samples - self.num_delay_samples]
            };
            out_samples[index] = delayed;
            self.push_sample(input);
        }
    }

    /// Copy the oldest available delayed samples without advancing the delay.
    pub fn peek_delay_line(&self, out_samples: &mut [f32]) -> usize {
        let count = self
            .num_delay_samples
            .min(self.history.len())
            .min(out_samples.len());
        for (destination, source) in out_samples[..count].iter_mut().zip(self.history.iter()) {
            *destination = *source;
        }
        count
    }

    /// Return the sample-path buffer offset used by the upstream accessor.
    pub fn get_buffer_offset_samples(&self) -> usize {
        self.num_buffer_offset_samples
    }
}
