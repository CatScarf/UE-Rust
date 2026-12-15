/// Runtime linear resampler supporting frame-ratio interpolation.
#[derive(Clone, Debug)]
pub struct FRuntimeResampler {
    current_input_frame_index_fp: i32,
    current_frame_ratio_fp: u32,
    target_frame_ratio_fp: u32,
    frame_ratio_frame_delta_fp: i32,
    num_frames_to_interpolate: i32,
    previous_frame: Vec<f32>,
}

impl FRuntimeResampler {
    /// Maximum supported frame ratio.
    pub const MAX_FRAME_RATIO: f32 = 100.0;
    /// Minimum supported frame ratio.
    pub const MIN_FRAME_RATIO: f32 = 0.01;
    /// Fixed-point scale for one input frame.
    const FP_SCALE: i32 = 65536;
    /// Float form of the fixed-point scale.
    const FP_SCALE_FLOAT: f32 = 65536.0;

    /// Create a resampler for the requested channel count.
    pub fn new(num_channels: i32) -> Self {
        let mut resampler = Self {
            current_input_frame_index_fp: 0,
            current_frame_ratio_fp: 0,
            target_frame_ratio_fp: 0,
            frame_ratio_frame_delta_fp: 0,
            num_frames_to_interpolate: 0,
            previous_frame: Vec::new(),
        };
        resampler.reset(num_channels);
        resampler
    }

    /// Reset the resampler state for a channel count.
    pub fn reset(&mut self, num_channels: i32) {
        let channels = num_channels.max(1) as usize;
        self.current_input_frame_index_fp = 0;
        self.current_frame_ratio_fp = Self::FP_SCALE as u32;
        self.target_frame_ratio_fp = Self::FP_SCALE as u32;
        self.frame_ratio_frame_delta_fp = 0;
        self.num_frames_to_interpolate = 0;
        self.previous_frame = vec![0.0; channels];
    }

    /// Set the input-frames-per-output-frame ratio and interpolation length.
    pub fn set_frame_ratio(&mut self, ratio: f32, desired_frames_to_interpolate: i32) {
        if !(Self::MIN_FRAME_RATIO..=Self::MAX_FRAME_RATIO).contains(&ratio) {
            return;
        }
        let ratio_fp = (ratio * Self::FP_SCALE_FLOAT).round() as u32;
        if desired_frames_to_interpolate <= 0 || ratio_fp == self.current_frame_ratio_fp {
            self.current_frame_ratio_fp = ratio_fp;
            self.target_frame_ratio_fp = ratio_fp;
            self.frame_ratio_frame_delta_fp = 0;
            self.num_frames_to_interpolate = 0;
            return;
        }
        self.target_frame_ratio_fp = ratio_fp;
        let ratio_change = self
            .target_frame_ratio_fp
            .abs_diff(self.current_frame_ratio_fp);
        let frame_delta = ratio_change.div_ceil(desired_frames_to_interpolate as u32);
        let interpolation_frames = ratio_change.checked_div(frame_delta).unwrap_or(0) as i32;
        if interpolation_frames > 0 {
            self.num_frames_to_interpolate = interpolation_frames;
            let delta = frame_delta as i32;
            self.frame_ratio_frame_delta_fp =
                if self.target_frame_ratio_fp < self.current_frame_ratio_fp {
                    -delta
                } else {
                    delta
                };
        } else {
            self.current_frame_ratio_fp = ratio_fp;
            self.target_frame_ratio_fp = ratio_fp;
            self.frame_ratio_frame_delta_fp = 0;
            self.num_frames_to_interpolate = 0;
        }
    }

    /// Map an output frame index to its fixed-point input frame index.
    pub fn map_output_frame_to_input_frame_fp(&self, output_frame_index: i32) -> i64 {
        let input_frame_index: i64;
        if self.num_frames_to_interpolate > 0 {
            if output_frame_index < self.num_frames_to_interpolate {
                let previous_index = output_frame_index as i64;
                let accumulation = self.frame_ratio_frame_delta_fp as i64
                    * (previous_index * (previous_index + 1) / 2);
                input_frame_index =
                    previous_index * self.current_frame_ratio_fp as i64 + accumulation;
            } else {
                let n = self.num_frames_to_interpolate as i64;
                let accumulation = self.frame_ratio_frame_delta_fp as i64 * (n * (n + 1) / 2);
                input_frame_index = n * self.current_frame_ratio_fp as i64
                    + accumulation
                    + (output_frame_index as i64 - n) * self.target_frame_ratio_fp as i64;
            }
        } else {
            input_frame_index = self.target_frame_ratio_fp as i64 * output_frame_index as i64;
        }
        input_frame_index + self.current_input_frame_index_fp as i64
    }

    /// Return the minimum input frames required to produce the requested output.
    pub fn get_num_input_frames_needed_to_produce_output_frames(
        &self,
        num_output_frames: i32,
    ) -> i32 {
        if num_output_frames > 0 {
            let input_frame_fp = self.map_output_frame_to_input_frame_fp(num_output_frames - 1);
            ((input_frame_fp + 2 * Self::FP_SCALE as i64) / Self::FP_SCALE as i64) as i32
        } else {
            0
        }
    }

    /// Return the maximum output frames producible from the supplied input frames.
    pub fn get_num_output_frames_produced_by_input_frames(&self, num_input_frames: i32) -> i32 {
        if num_input_frames <= 0 {
            return 0;
        }
        let input_frame_index_fp = (num_input_frames as i64 - 1) * Self::FP_SCALE as i64;
        let relative = input_frame_index_fp - self.current_input_frame_index_fp as i64;
        let output_frame_index: i32;
        if relative <= 0 {
            output_frame_index = -1;
        } else if self.num_frames_to_interpolate > 0 {
            let breakpoint =
                self.map_output_frame_to_input_frame_fp(self.num_frames_to_interpolate);
            if input_frame_index_fp > breakpoint {
                output_frame_index = self.num_frames_to_interpolate
                    + ((input_frame_index_fp - breakpoint - 1) / self.target_frame_ratio_fp as i64)
                        as i32;
            } else {
                let mut lower = 0i32;
                let mut upper = self.num_frames_to_interpolate;
                while upper > lower + 1 {
                    let middle = (lower + upper) / 2;
                    if self.map_output_frame_to_input_frame_fp(middle) < input_frame_index_fp {
                        lower = middle;
                    } else {
                        upper = middle;
                    }
                }
                output_frame_index = lower;
            }
        } else {
            output_frame_index = ((relative - 1) / self.target_frame_ratio_fp as i64) as i32;
        }
        output_frame_index + 1
    }

    /// Resample interleaved input into interleaved output, returning consumed and produced frames.
    pub fn process_interleaved(&mut self, input: &[f32], output: &mut [f32]) -> (i32, i32) {
        let num_channels = self.previous_frame.len();
        if num_channels == 0 {
            return (0, 0);
        }
        let num_input_frames = (input.len() / num_channels) as i32;
        let num_output_frames = (output.len() / num_channels) as i32;
        if num_input_frames < 1 || num_output_frames < 1 {
            return (0, 0);
        }
        if self.current_input_frame_index_fp == 0
            && self.target_frame_ratio_fp == Self::FP_SCALE as u32
            && self.num_frames_to_interpolate == 0
        {
            let frames = num_input_frames.min(num_output_frames) as usize;
            let samples = frames * num_channels;
            output[..samples].copy_from_slice(&input[..samples]);
            return (frames as i32, frames as i32);
        }
        let mut output_frames = num_output_frames;
        let frames_needed =
            self.get_num_input_frames_needed_to_produce_output_frames(output_frames);
        if frames_needed > num_input_frames {
            output_frames = self.get_num_output_frames_produced_by_input_frames(num_input_frames);
        }
        let final_num_frames_to_interpolate =
            (self.num_frames_to_interpolate - output_frames).max(0);
        let mut input_frame_index_fp = self.current_input_frame_index_fp;
        let mut input_frame_ratio_fp = self.current_frame_ratio_fp;
        let mut num_frames_to_interpolate = self.num_frames_to_interpolate;
        let output_stride = num_channels;
        let output_end_index = output_frames as usize * output_stride;
        let mut output_sample_index = 0usize;

        while input_frame_index_fp < 0 && output_sample_index < output_end_index {
            let alpha = (input_frame_index_fp + Self::FP_SCALE) as f32 / Self::FP_SCALE_FLOAT;
            for (channel, previous) in self
                .previous_frame
                .iter()
                .copied()
                .enumerate()
                .take(num_channels)
            {
                let current = input.get(channel).copied().unwrap_or(0.0);
                if let Some(slot) = output.get_mut(output_sample_index + channel) {
                    *slot = previous + (current - previous) * alpha;
                }
            }
            output_sample_index += output_stride;
            if num_frames_to_interpolate > 0 {
                num_frames_to_interpolate -= 1;
                if num_frames_to_interpolate == 0 {
                    input_frame_ratio_fp = self.target_frame_ratio_fp;
                    self.frame_ratio_frame_delta_fp = 0;
                } else {
                    input_frame_ratio_fp =
                        (input_frame_ratio_fp as i32 + self.frame_ratio_frame_delta_fp) as u32;
                }
            }
            input_frame_index_fp += input_frame_ratio_fp as i32;
        }

        let interpolation_end = output_end_index
            .min(output_sample_index + num_frames_to_interpolate.max(0) as usize * output_stride);
        while output_sample_index < interpolation_end {
            let lower = (input_frame_index_fp / Self::FP_SCALE) as usize * num_channels;
            let upper = lower + num_channels;
            let alpha = (input_frame_index_fp & (Self::FP_SCALE - 1)) as f32 / Self::FP_SCALE_FLOAT;
            for channel in 0..num_channels {
                let a = input.get(lower + channel).copied().unwrap_or(0.0);
                let b = input.get(upper + channel).copied().unwrap_or(0.0);
                if let Some(slot) = output.get_mut(output_sample_index + channel) {
                    *slot = a + (b - a) * alpha;
                }
            }
            input_frame_ratio_fp =
                (input_frame_ratio_fp as i32 + self.frame_ratio_frame_delta_fp) as u32;
            input_frame_index_fp += input_frame_ratio_fp as i32;
            output_sample_index += output_stride;
        }
        while output_sample_index < output_end_index {
            let lower = (input_frame_index_fp / Self::FP_SCALE) as usize * num_channels;
            let upper = lower + num_channels;
            let alpha = (input_frame_index_fp & (Self::FP_SCALE - 1)) as f32 / Self::FP_SCALE_FLOAT;
            for channel in 0..num_channels {
                let a = input.get(lower + channel).copied().unwrap_or(0.0);
                let b = input.get(upper + channel).copied().unwrap_or(0.0);
                if let Some(slot) = output.get_mut(output_sample_index + channel) {
                    *slot = a + (b - a) * alpha;
                }
            }
            input_frame_index_fp += self.target_frame_ratio_fp as i32;
            output_sample_index += output_stride;
        }

        self.num_frames_to_interpolate = final_num_frames_to_interpolate;
        let consumed = if input_frame_index_fp < 0 {
            0
        } else {
            (input_frame_index_fp / Self::FP_SCALE + 1).min(num_input_frames)
        };
        if consumed > 0 {
            let sample_index = (consumed as usize - 1) * num_channels;
            if input_frame_index_fp < consumed * Self::FP_SCALE {
                for (channel, slot) in self
                    .previous_frame
                    .iter_mut()
                    .enumerate()
                    .take(num_channels)
                {
                    *slot = input.get(sample_index + channel).copied().unwrap_or(0.0);
                }
            }
            input_frame_index_fp -= consumed * Self::FP_SCALE;
        }
        if self.num_frames_to_interpolate <= 0 {
            self.num_frames_to_interpolate = 0;
            self.current_frame_ratio_fp = self.target_frame_ratio_fp;
            self.frame_ratio_frame_delta_fp = 0;
        } else {
            self.current_frame_ratio_fp = input_frame_ratio_fp;
        }
        self.current_input_frame_index_fp = input_frame_index_fp;
        (consumed, output_frames)
    }
}
