use crate::dsp;

/// A fractional delay line using linear interpolation between integer samples.
pub struct FLinearInterpFractionalDelay {
    max_delay: usize,
    num_internal_buffer_samples: usize,
    history: Vec<f32>,
}

impl FLinearInterpFractionalDelay {
    /// Create a fractional delay line with a maximum delay and internal block size.
    pub fn new(max_delay: i32, max_num_internal_buffer_samples: i32) -> Self {
        let max_delay = if max_delay < 1 { 1 } else { max_delay as usize };
        let mut internal = max_num_internal_buffer_samples;
        while internal % 4 != 0 {
            internal -= 1;
        }
        if internal < 1 {
            internal = 4;
        }
        Self {
            max_delay,
            num_internal_buffer_samples: internal as usize,
            history: vec![0.0; max_delay + 1],
        }
    }

    /// Process input samples with per-sample fractional delays.
    pub fn process_audio(
        &mut self,
        in_samples: &[f32],
        in_delays: &[f32],
        out_samples: &mut [f32],
    ) {
        assert!(
            out_samples.len() >= in_samples.len(),
            "Output buffer must be at least as long as the input"
        );
        if in_samples.len() != in_delays.len() {
            out_samples[..in_samples.len()].fill(0.0);
            return;
        }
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

    /// Process one bounded block against the continuous delay history.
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
        let mut combined = Vec::with_capacity(max_delay + 1 + count);
        combined.extend_from_slice(&self.history);
        combined.extend_from_slice(in_samples);
        let max_delay_f32 = max_delay as f32;
        for index in 0..count {
            let delay = dsp::clamp(in_delays[index], 0.0, max_delay_f32);
            let floor = delay.floor();
            let fraction = delay - floor;
            let upper_index = max_delay + index - floor as usize;
            let lower_index = upper_index + 1;
            out_samples[index] =
                combined[upper_index] * fraction + combined[lower_index] * (1.0 - fraction);
        }
        self.history
            .copy_from_slice(&combined[combined.len() - (max_delay + 1)..]);
    }

    /// Clear the delay line history to silence.
    pub fn reset(&mut self) {
        self.history.fill(0.0);
    }
}
