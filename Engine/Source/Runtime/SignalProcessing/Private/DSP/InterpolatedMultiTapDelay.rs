use crate::vector_linear_resampler::FVectorLinearResampler;

/// Delay line supporting multiple interpolated tap reads before advancing.
#[derive(Clone, Debug, Default)]
pub struct FInterpolatedMultiTapDelay {
    write_index: i32,
    delay_line: Vec<f32>,
    wrap_buffer: Vec<f32>,
    resampler: FVectorLinearResampler,
}

impl FInterpolatedMultiTapDelay {
    /// Create an uninitialized multi-tap delay line.
    pub fn new() -> Self {
        Self::default()
    }

    /// Allocate the delay and wrap buffers with the requested sample count.
    pub fn init(&mut self, in_delay_buffer_samples: i32) {
        self.write_index = 0;
        let num_samples = in_delay_buffer_samples.max(0) as usize;
        self.delay_line = vec![0.0; num_samples];
        self.wrap_buffer = vec![0.0; num_samples];
    }

    /// Advance the write cursor by one block of input samples.
    pub fn advance(&mut self, in_buffer: &[f32]) {
        let in_num_samples = in_buffer.len();
        let delay_buffer_num_samples = self.delay_line.len();
        if in_num_samples == 0 || delay_buffer_num_samples == 0 {
            return;
        }
        let write_index = self.write_index.max(0) as usize;
        if write_index + in_num_samples > delay_buffer_num_samples {
            let first_half_size = delay_buffer_num_samples - write_index;
            if first_half_size > 0 {
                let copy_count = first_half_size.min(in_buffer.len());
                self.delay_line[write_index..write_index + copy_count]
                    .copy_from_slice(&in_buffer[..copy_count]);
            }
            let second_half_size = in_num_samples.saturating_sub(first_half_size);
            if second_half_size > 0 {
                let copy_count = second_half_size.min(delay_buffer_num_samples);
                if let Some(source) = in_buffer.get(first_half_size..first_half_size + copy_count) {
                    self.delay_line[..copy_count].copy_from_slice(source);
                }
            }
            self.write_index = (second_half_size % delay_buffer_num_samples) as i32;
        } else {
            self.delay_line[write_index..write_index + in_num_samples].copy_from_slice(in_buffer);
            self.write_index = ((write_index + in_num_samples) % delay_buffer_num_samples) as i32;
        }
    }

    /// Read and interpolate a range of delayed samples, returning the fractional state.
    pub fn read(
        &mut self,
        start_num_delay_samples: u32,
        start_sample_fraction: u32,
        end_num_delay_samples: u32,
        out_buffer: &mut [f32],
    ) -> u32 {
        let output_num_samples = out_buffer.len();
        let mut delay_buffer_num_samples = self.delay_line.len();
        if output_num_samples > delay_buffer_num_samples {
            delay_buffer_num_samples = 2 * output_num_samples + 1;
            self.delay_line.clear();
            self.delay_line.resize(delay_buffer_num_samples, 0.0);
        }
        if delay_buffer_num_samples == 0 || output_num_samples == 0 {
            return 0;
        }
        let delay_buffer_len = delay_buffer_num_samples as i32;
        let write_index = self.write_index.clamp(0, delay_buffer_len - 1);
        let start_delay = (start_num_delay_samples as i32).clamp(0, delay_buffer_len - 1);
        let end_delay = (end_num_delay_samples as i32).clamp(0, delay_buffer_len - 1);
        let mut start_sample = write_index - output_num_samples as i32 - start_delay;
        let end_sample = write_index - end_delay;
        let sample_stride =
            ((end_sample - start_sample) as f32 / output_num_samples as f32).clamp(0.25, 4.0);
        let fixed_sample_rate = (sample_stride * 65536.0) as u32;
        start_sample = start_sample.rem_euclid(delay_buffer_len);
        self.resampler.current_frame_fraction = start_sample_fraction;
        let frames_needed = self
            .resampler
            .source_frames_needed(output_num_samples as u32, fixed_sample_rate)
            as usize;
        let start = start_sample as usize;
        let wrap_needed = start + frames_needed >= delay_buffer_num_samples;
        if wrap_needed {
            if self.wrap_buffer.len() < frames_needed {
                self.wrap_buffer.resize(frames_needed, 0.0);
            }
            let num_samples_to_end = delay_buffer_num_samples - start;
            let second_buffer_num_samples = frames_needed.saturating_sub(num_samples_to_end);
            let copied_to_end = num_samples_to_end.min(self.delay_line.len() - start);
            self.wrap_buffer[..copied_to_end]
                .copy_from_slice(&self.delay_line[start..start + copied_to_end]);
            let remaining = second_buffer_num_samples.min(delay_buffer_num_samples - copied_to_end);
            let copy_from_start = remaining.min(start);
            if copy_from_start > 0 {
                self.wrap_buffer[copied_to_end..copied_to_end + copy_from_start]
                    .copy_from_slice(&self.delay_line[..copy_from_start]);
            }
            self.wrap_buffer[copied_to_end + copy_from_start..frames_needed].fill(0.0);
        }
        let Self {
            resampler,
            delay_line,
            wrap_buffer,
            ..
        } = self;
        if wrap_needed {
            resampler.resample_mono(
                output_num_samples as u32,
                fixed_sample_rate,
                wrap_buffer,
                out_buffer,
            );
        } else {
            let source = delay_line
                .get(start..start + frames_needed)
                .unwrap_or(&delay_line[start.min(delay_line.len())..]);
            resampler.resample_mono(
                output_num_samples as u32,
                fixed_sample_rate,
                source,
                out_buffer,
            );
        }
        self.resampler.current_frame_fraction
    }

    /// Zero all delayed samples without changing the allocated capacity.
    pub fn reset(&mut self) {
        self.delay_line.fill(0.0);
    }

    /// Return whether the delay line has been allocated.
    pub fn is_initialized(&self) -> bool {
        !self.delay_line.is_empty()
    }
}
