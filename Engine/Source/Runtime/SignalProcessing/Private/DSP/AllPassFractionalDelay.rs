use crate::dsp;

/// A fractional delay implemented with a first-order all-pass filter.
pub struct FAllPassFractionalDelay {
    max_delay: usize,
    num_internal_buffer_samples: usize,
    z1: f32,
    history: Vec<f32>,
}

impl FAllPassFractionalDelay {
    /// Create a fractional delay with a fixed maximum delay and block size.
    pub fn new(max_delay: i32, num_internal_buffer_samples: i32) -> Self {
        let max_delay = if max_delay < 1 { 1 } else { max_delay as usize };
        let num_internal_buffer_samples = if num_internal_buffer_samples < 1 {
            32
        } else {
            num_internal_buffer_samples as usize
        };
        Self {
            max_delay,
            num_internal_buffer_samples,
            z1: 0.0,
            history: vec![0.0; max_delay],
        }
    }

    /// Process delayed input samples with per-sample fractional delay values.
    pub fn process_audio(
        &mut self,
        in_samples: &[f32],
        in_delays: &[f32],
        out_samples: &mut [f32],
    ) {
        assert!(
            in_samples.len() == in_delays.len(),
            "Input buffers must be equal length"
        );
        assert!(
            out_samples.len() >= in_samples.len(),
            "Output buffer must be at least as long as the input"
        );
        let mut remaining = in_samples.len();
        let mut offset = 0;
        while remaining > 0 {
            let count = remaining.min(self.num_internal_buffer_samples);
            self.process_audio_block(
                &in_samples[offset..offset + count],
                &in_delays[offset..offset + count],
                &mut out_samples[offset..offset + count],
            );
            offset += count;
            remaining -= count;
        }
    }

    /// Process one bounded block with continuous delay history.
    fn process_audio_block(
        &mut self,
        in_samples: &[f32],
        in_delays: &[f32],
        out_samples: &mut [f32],
    ) {
        let count = in_samples.len();
        if count == 0 {
            return;
        }
        let max_delay = self.max_delay;
        let mut combined = Vec::with_capacity(max_delay + count);
        combined.extend_from_slice(&self.history);
        combined.extend_from_slice(in_samples);
        let mut previous_output = self.z1;
        for index in 0..count {
            let delay = dsp::clamp(in_delays[index], 0.5, max_delay as f32);
            let shifted = delay + 0.5;
            let floor = shifted.floor();
            let fractional = shifted - floor;
            let alpha = fractional - 0.5;
            let coefficient = alpha / (2.5 - fractional);
            let integer_delay = floor as usize;
            let delay_position = index + max_delay - integer_delay;
            out_samples[index] = combined[delay_position - 1]
                + coefficient * combined[delay_position]
                - coefficient * previous_output;
            previous_output = out_samples[index];
        }
        self.z1 = previous_output;
        self.history
            .copy_from_slice(&combined[combined.len() - max_delay..]);
    }

    /// Clear the delay history and all-pass state.
    pub fn reset(&mut self) {
        self.history.fill(0.0);
        self.z1 = 0.0;
    }
}
