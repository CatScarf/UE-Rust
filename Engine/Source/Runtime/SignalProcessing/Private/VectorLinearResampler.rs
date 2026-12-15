/// Scalar port of the fixed-point vector linear resampler.
#[derive(Clone, Debug, Default)]
pub struct FVectorLinearResampler {
    pub current_frame_fraction: u32,
}

impl FVectorLinearResampler {
    /// Return the number of source frames required for the requested output.
    pub fn source_frames_needed(
        &self,
        output_frames_needed: u32,
        fixed_point_sample_rate: u32,
    ) -> u32 {
        let farthest_position = self.current_frame_fraction.wrapping_add(
            output_frames_needed
                .wrapping_sub(1)
                .wrapping_mul(fixed_point_sample_rate),
        );
        (farthest_position >> 16) + 2
    }

    /// Resample one mono channel and return the number of source frames consumed.
    pub fn resample_mono(
        &mut self,
        output_frames_needed: u32,
        fixed_point_sample_rate: u32,
        source_frames: &[f32],
        output_frames: &mut [f32],
    ) -> u32 {
        let farthest_position_fixed = self.current_frame_fraction.wrapping_add(
            output_frames_needed
                .wrapping_sub(1)
                .wrapping_mul(fixed_point_sample_rate),
        );
        let next_run_start_position_fixed =
            farthest_position_fixed.wrapping_add(fixed_point_sample_rate);
        let mut current_frame_fixed = self.current_frame_fraction;
        for output_index in 0..output_frames_needed as usize {
            let source_offset = (current_frame_fixed >> 16) as usize;
            let current_fraction = current_frame_fixed & 0xffff;
            let lerp_factor = current_fraction as f32 * (1.0 / 65536.0);
            current_frame_fixed = current_frame_fixed.wrapping_add(fixed_point_sample_rate);
            let sample1 = source_frames.get(source_offset).copied().unwrap_or(0.0);
            let sample2 = source_frames.get(source_offset + 1).copied().unwrap_or(0.0);
            if let Some(output) = output_frames.get_mut(output_index) {
                *output = sample1 * (1.0 - lerp_factor) + lerp_factor * sample2;
            }
        }
        self.current_frame_fraction =
            next_run_start_position_fixed.wrapping_sub(farthest_position_fixed & !0xffff);
        farthest_position_fixed >> 16
    }

    /// Resample two deinterleaved channels stored with explicit frame strides.
    pub fn resample_stereo(
        &mut self,
        output_frames_needed: u32,
        fixed_point_sample_rate: u32,
        source_frames: &[f32],
        source_frames_stride_floats: u32,
        output_frames: &mut [f32],
        output_frames_stride_floats: u32,
    ) -> u32 {
        let farthest_position_fixed = self.current_frame_fraction.wrapping_add(
            output_frames_needed
                .wrapping_sub(1)
                .wrapping_mul(fixed_point_sample_rate),
        );
        let next_run_start_position_fixed =
            farthest_position_fixed.wrapping_add(fixed_point_sample_rate);
        let mut current_frame_fixed = self.current_frame_fraction;
        for output_index in 0..output_frames_needed as usize {
            let source_offset = (current_frame_fixed >> 16) as usize;
            let current_fraction = current_frame_fixed & 0xffff;
            let lerp_factor = current_fraction as f32 * (1.0 / 65536.0);
            current_frame_fixed = current_frame_fixed.wrapping_add(fixed_point_sample_rate);
            let left1 = source_frames.get(source_offset).copied().unwrap_or(0.0);
            let left2 = source_frames.get(source_offset + 1).copied().unwrap_or(0.0);
            let right_index = source_offset + source_frames_stride_floats as usize;
            let right1 = source_frames.get(right_index).copied().unwrap_or(0.0);
            let right2 = source_frames.get(right_index + 1).copied().unwrap_or(0.0);
            if let Some(output) = output_frames.get_mut(output_index) {
                *output = left1 * (1.0 - lerp_factor) + lerp_factor * left2;
            }
            let right_output_index = output_index + output_frames_stride_floats as usize;
            if let Some(output) = output_frames.get_mut(right_output_index) {
                *output = right1 * (1.0 - lerp_factor) + lerp_factor * right2;
            }
        }
        self.current_frame_fraction =
            next_run_start_position_fixed.wrapping_sub(farthest_position_fixed & !0xffff);
        farthest_position_fixed >> 16
    }
}
