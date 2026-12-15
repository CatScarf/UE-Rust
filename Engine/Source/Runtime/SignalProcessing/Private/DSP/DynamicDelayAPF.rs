use crate::dsp::FLinearEase;
use crate::float_array_math;
use crate::linear_interp_fractional_delay::FLinearInterpFractionalDelay;
use std::collections::VecDeque;

/// An all-pass filter with a per-sample adjustable fractional delay.
pub struct FDynamicDelayAPF {
    g: FLinearEase,
    ease_time_in_sec: f32,
    num_delay_samples: i32,
    num_internal_buffer_samples: i32,
    integer_delay_line: VecDeque<f32>,
    fractional_delay_line: FLinearInterpFractionalDelay,
}

impl FDynamicDelayAPF {
    /// Create a dynamic all-pass filter with a delay range and gain.
    pub fn new(
        g: f32,
        min_delay: i32,
        max_delay: i32,
        max_num_internal_buffer_samples: i32,
        sample_rate: f32,
    ) -> Self {
        let num_delay_samples = (min_delay - 1).max(0);
        let mut internal = max_num_internal_buffer_samples;
        let max_buffer_samples = num_delay_samples.min(max_num_internal_buffer_samples);
        if internal > max_buffer_samples {
            internal = max_buffer_samples;
            internal -= internal % 4;
        }
        if internal < 1 {
            internal = 1;
        }
        let mut g_ease = FLinearEase::new();
        g_ease.init(sample_rate);
        g_ease.set_value(g, 0.0);
        Self {
            g: g_ease,
            ease_time_in_sec: 1.0,
            num_delay_samples,
            num_internal_buffer_samples: internal,
            integer_delay_line: VecDeque::from(vec![0.0; num_delay_samples as usize]),
            fractional_delay_line: FLinearInterpFractionalDelay::new(
                max_delay - min_delay + 1,
                internal,
            ),
        }
    }

    /// Set the all-pass gain with the configured ease time.
    pub fn set_g(&mut self, g: f32) {
        let time_sec = self.ease_time_in_sec;
        self.g.set_value(g, time_sec);
    }

    /// Set the gain smoothing time in seconds.
    pub fn set_ease_time_in_sec(&mut self, ease_time_in_sec: f32) {
        self.ease_time_in_sec = ease_time_in_sec;
    }

    /// Reset the integer and fractional delay lines.
    pub fn reset(&mut self) {
        for value in &mut self.integer_delay_line {
            *value = 0.0;
        }
        self.fractional_delay_line.reset();
    }

    /// Process input samples with per-sample delay values.
    pub fn process_audio(
        &mut self,
        in_samples: &[f32],
        in_sample_delays: &[f32],
        out_samples: &mut [f32],
    ) {
        assert!(
            out_samples.len() >= in_samples.len(),
            "Output buffer must be at least as long as the input"
        );
        if in_samples.len() != in_sample_delays.len() {
            out_samples[..in_samples.len()].fill(0.0);
            return;
        }
        let mut remaining = in_samples.len();
        let mut offset = 0;
        while remaining > 0 {
            let count = remaining.min(self.num_internal_buffer_samples as usize);
            self.process_audio_block(
                &in_samples[offset..offset + count],
                &in_sample_delays[offset..offset + count],
                &mut out_samples[offset..offset + count],
            );
            offset += count;
            remaining -= count;
        }
    }

    /// Process one bounded block through the integer and fractional delay stages.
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
        let mut work_a = vec![0.0f32; count];
        for (index, value) in self.integer_delay_line.iter().take(count).enumerate() {
            work_a[index] = *value;
        }
        let adjusted_delays: Vec<f32> = in_delays
            .iter()
            .map(|delay| *delay - self.num_delay_samples as f32)
            .collect();
        let mut work_b = vec![0.0f32; count];
        self.fractional_delay_line
            .process_audio(&work_a, &adjusted_delays, &mut work_b);
        let last_g = self.g.get_next_value();
        let current_g = self.g.get_next_value_ticks(count as i32 - 1);
        work_a.copy_from_slice(&work_b);
        float_array_math::array_fade_in_place(&mut work_a, last_g, current_g);
        let mut delay_line_input = vec![0.0f32; count];
        for index in 0..count {
            delay_line_input[index] = in_samples[index] + work_a[index];
        }
        for _ in 0..count {
            self.integer_delay_line.pop_front();
        }
        for value in &delay_line_input {
            self.integer_delay_line.push_back(*value);
        }
        let mut faded = delay_line_input;
        float_array_math::array_fade_in_place(&mut faded, -last_g, -current_g);
        for index in 0..count {
            out_samples[index] = faded[index] + work_b[index];
        }
    }
}
