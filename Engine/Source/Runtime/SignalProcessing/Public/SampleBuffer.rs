/// Conversion from an input sample type into a target sample buffer type.
pub trait TSampleBufferSource<T> {
    /// Convert one source sample into the target type.
    fn to_sample(&self) -> T;
}

impl TSampleBufferSource<f32> for f32 {
    /// Convert a float source sample into float.
    fn to_sample(&self) -> f32 {
        *self
    }
}

impl TSampleBufferSource<f32> for i16 {
    /// Convert a PCM16 source sample into normalized float.
    fn to_sample(&self) -> f32 {
        *self as f32 / i16::MAX as f32
    }
}

impl TSampleBufferSource<i16> for f32 {
    /// Convert a normalized float sample into PCM16.
    fn to_sample(&self) -> i16 {
        (self.clamp(-1.0, 1.0) * i16::MAX as f32) as i16
    }
}

impl TSampleBufferSource<i16> for i16 {
    /// Convert a PCM16 source sample into PCM16.
    fn to_sample(&self) -> i16 {
        *self
    }
}

/// Operations required of the sample type stored by a sample buffer.
pub trait TSampleBufferValue: Copy + Default {
    /// Convert a normalized float into the stored sample type.
    fn from_float(value: f32) -> Self;
    /// Convert the stored sample into a normalized float.
    fn to_float(self) -> f32;
    /// Convert a raw interpolated float into the stored sample type.
    fn from_interpolated(value: f32) -> Self;
    /// Convert the stored sample into a raw interpolated float.
    fn to_interpolated(self) -> f32;
    /// Clamp the sample to the requested ceiling.
    fn clamp_ceiling(&mut self, ceiling: f32);
    /// Add another stored sample into this one.
    fn add_sample(&mut self, rhs: Self);
}

impl TSampleBufferValue for f32 {
    /// Convert a normalized float into float.
    fn from_float(value: f32) -> f32 {
        value
    }

    /// Convert a float sample into normalized float.
    fn to_float(self) -> f32 {
        self
    }

    /// Convert a raw interpolated float into float.
    fn from_interpolated(value: f32) -> f32 {
        value
    }

    /// Convert a float sample into a raw interpolated float.
    fn to_interpolated(self) -> f32 {
        self
    }

    /// Clamp a float sample to the mirrored ceiling.
    fn clamp_ceiling(&mut self, ceiling: f32) {
        *self = self.clamp(-ceiling, ceiling);
    }

    /// Add another float sample.
    fn add_sample(&mut self, rhs: f32) {
        *self += rhs;
    }
}

impl TSampleBufferValue for i16 {
    /// Convert a normalized float into PCM16.
    fn from_float(value: f32) -> i16 {
        (value.clamp(-1.0, 1.0) * i16::MAX as f32) as i16
    }

    /// Convert a PCM16 sample into normalized float.
    fn to_float(self) -> f32 {
        self as f32 / i16::MAX as f32
    }

    /// Convert a raw interpolated float into PCM16.
    fn from_interpolated(value: f32) -> i16 {
        value as i16
    }

    /// Convert a PCM16 sample into a raw interpolated float.
    fn to_interpolated(self) -> f32 {
        self as f32
    }

    /// Clamp a PCM16 sample to the requested ceiling.
    fn clamp_ceiling(&mut self, ceiling: f32) {
        let clamped_ceiling = ceiling.clamp(0.0, 1.0);
        let clamp_min = (clamped_ceiling * -i16::MAX as f32) as i16;
        let clamp_max = (clamped_ceiling * i16::MAX as f32) as i16;
        *self = (*self).clamp(clamp_min, clamp_max);
    }

    /// Add another PCM16 sample with wrapping arithmetic.
    fn add_sample(&mut self, rhs: i16) {
        *self = self.wrapping_add(rhs);
    }
}

/// Owned interleaved sample buffer with frame, channel and rate metadata.
#[derive(Clone)]
pub struct TSampleBuffer<T> {
    raw_pcm_data: Vec<T>,
    num_samples: i32,
    num_frames: i32,
    num_channels: i32,
    sample_rate: i32,
    sample_duration: f32,
}

impl<T: TSampleBufferValue> Default for TSampleBuffer<T> {
    /// Create an empty sample buffer.
    fn default() -> Self {
        Self {
            raw_pcm_data: Vec::new(),
            num_samples: 0,
            num_frames: 0,
            num_channels: 0,
            sample_rate: 0,
            sample_duration: 0.0,
        }
    }
}

/// Default PCM16 sample buffer compatible with sound wave data.
pub type FSampleBuffer = TSampleBuffer<i16>;

impl<T: TSampleBufferValue> TSampleBuffer<T> {
    /// Create an empty sample buffer.
    pub fn new() -> Self {
        Self::default()
    }

    /// Create a sample buffer from source samples and audio metadata.
    pub fn from_buffer<S: TSampleBufferSource<T>>(
        in_buffer: &[S],
        in_num_channels: i32,
        in_sample_rate: i32,
    ) -> Self {
        let mut buffer = Self::new();
        buffer.copy_from(in_buffer, in_num_channels, in_sample_rate);
        buffer
    }

    /// Replace the buffer contents and metadata from source samples.
    pub fn copy_from<S: TSampleBufferSource<T>>(
        &mut self,
        in_array: &[S],
        in_num_channels: i32,
        in_sample_rate: i32,
    ) {
        self.num_samples = in_array.len() as i32;
        self.num_channels = in_num_channels;
        self.num_frames = if in_num_channels > 0 {
            self.num_samples / in_num_channels
        } else {
            0
        };
        self.sample_rate = in_sample_rate;
        self.sample_duration = if in_sample_rate != 0 {
            self.num_frames as f32 / in_sample_rate as f32
        } else {
            0.0
        };
        self.raw_pcm_data = in_array
            .iter()
            .map(TSampleBufferSource::to_sample)
            .collect();
    }

    /// Append source samples to the buffer.
    pub fn append<S: TSampleBufferSource<T>>(&mut self, input_buffer: &[S]) {
        self.raw_pcm_data
            .extend(input_buffer.iter().map(TSampleBufferSource::to_sample));
        self.num_samples = self.raw_pcm_data.len() as i32;
        self.num_frames = if self.num_channels > 0 {
            self.num_samples / self.num_channels
        } else {
            0
        };
        self.sample_duration = if self.sample_rate != 0 {
            self.num_frames as f32 / self.sample_rate as f32
        } else {
            0.0
        };
    }

    /// Append source samples while also setting the channel count and sample rate.
    pub fn append_with_format<S: TSampleBufferSource<T>>(
        &mut self,
        input_buffer: &[S],
        in_num_channels: i32,
        in_sample_rate: i32,
    ) {
        self.num_channels = in_num_channels;
        self.sample_rate = in_sample_rate;
        self.append(input_buffer);
    }

    /// Clear the buffer contents and metadata.
    pub fn reset(&mut self) {
        self.raw_pcm_data.clear();
        self.num_samples = 0;
        self.num_frames = 0;
        self.num_channels = 0;
        self.sample_rate = 0;
        self.sample_duration = 0.0;
    }

    /// Return the owned interleaved sample data.
    pub fn get_data(&self) -> &[T] {
        &self.raw_pcm_data
    }

    /// Return an immutable array view of the sample data.
    pub fn get_array_view(&self) -> &[T] {
        &self.raw_pcm_data
    }

    /// Return a mutable array view of the sample data.
    pub fn get_array_view_mut(&mut self) -> &mut [T] {
        &mut self.raw_pcm_data
    }

    /// Return the number of samples in the buffer.
    pub fn get_num_samples(&self) -> i32 {
        self.num_samples
    }

    /// Return the number of frames in the buffer.
    pub fn get_num_frames(&self) -> i32 {
        self.num_frames
    }

    /// Return the number of channels in the buffer.
    pub fn get_num_channels(&self) -> i32 {
        self.num_channels
    }

    /// Return the sample rate of the buffer.
    pub fn get_sample_rate(&self) -> i32 {
        self.sample_rate
    }

    /// Return the duration of the buffer in seconds.
    pub fn get_sample_duration(&self) -> f32 {
        self.sample_duration
    }

    /// Downmix or upmix the buffer using the channel-modulo assumption.
    pub fn mix_buffer_to_channels(&mut self, in_num_channels: i32) {
        if self.raw_pcm_data.is_empty() || in_num_channels <= 0 || self.num_channels <= 0 {
            return;
        }
        let target_channels = in_num_channels as usize;
        let source_channels = self.num_channels as usize;
        let num_frames = self.num_frames.max(0) as usize;
        let mut temp_buffer = vec![T::default(); target_channels * num_frames];
        for frame in 0..num_frames {
            for channel in 0..source_channels {
                let source_index = frame * source_channels + channel;
                let destination_index = frame * target_channels + channel % target_channels;
                if let (Some(source), Some(destination)) = (
                    self.raw_pcm_data.get(source_index),
                    temp_buffer.get_mut(destination_index),
                ) {
                    destination.add_sample(*source);
                }
            }
        }
        self.num_channels = in_num_channels;
        self.num_frames = num_frames as i32;
        self.num_samples = self.num_frames * self.num_channels;
        self.raw_pcm_data = temp_buffer;
    }

    /// Clamp every sample to the requested mirrored ceiling.
    pub fn clamp(&mut self, ceiling: f32) {
        for sample in &mut self.raw_pcm_data {
            sample.clamp_ceiling(ceiling);
        }
    }

    /// Append zero frames, optionally rounding the frame count up to a power of two.
    pub fn zero_pad(&mut self, num_frames_to_append: i32) {
        let frames_to_append = if num_frames_to_append == 0 {
            round_up_to_power_of_two(self.num_frames) - self.num_frames
        } else {
            num_frames_to_append
        };
        if frames_to_append <= 0 || self.num_channels <= 0 {
            return;
        }
        let samples_to_add = frames_to_append.saturating_mul(self.num_channels);
        self.raw_pcm_data.resize(
            self.raw_pcm_data.len() + samples_to_add as usize,
            T::default(),
        );
        self.num_frames += frames_to_append;
        self.num_samples = self.num_frames * self.num_channels;
    }

    /// Resize the buffer to an exact number of frames.
    pub fn set_num_frames(&mut self, in_num_frames: i32) {
        if self.num_channels <= 0 {
            return;
        }
        let num_samples = in_num_frames.max(0).saturating_mul(self.num_channels);
        self.raw_pcm_data.resize(num_samples as usize, T::default());
        self.num_samples = self.raw_pcm_data.len() as i32;
        self.num_frames = self.num_samples / self.num_channels;
    }

    /// Read a wrapped interpolated multichannel frame at a fractional frame index.
    pub fn get_audio_frame_at_fractional_index(&self, in_index: f32, out_frame: &mut [T]) -> f32 {
        if self.num_frames <= 0 {
            return in_index;
        }
        let wrapped_index = in_index % self.num_frames as f32;
        self.get_audio_frame_at_fractional_index_internal(wrapped_index, out_frame);
        wrapped_index
    }

    /// Read a wrapped interpolated multichannel frame at a playback phase.
    pub fn get_audio_frame_at_phase(&self, in_phase: f32, out_frame: &mut [T]) -> f32 {
        let wrapped_phase = in_phase % 1.0;
        if self.num_frames > 0 {
            self.get_audio_frame_at_fractional_index_internal(
                wrapped_phase * self.num_frames as f32,
                out_frame,
            );
        }
        wrapped_phase
    }

    /// Read a wrapped interpolated multichannel frame at a time in seconds.
    pub fn get_audio_frame_at_time(&self, in_time_sec: f32, out_frame: &mut [T]) -> f32 {
        let mut wrapped_time = in_time_sec;
        if self.sample_duration > 0.0 && wrapped_time >= self.sample_duration {
            wrapped_time -= self.sample_duration;
        }
        if wrapped_time < 0.0 {
            wrapped_time = 0.0;
        }
        if self.sample_duration > 0.0 {
            self.get_audio_frame_at_fractional_index_internal(
                self.num_samples as f32 * (wrapped_time / self.sample_duration),
                out_frame,
            );
        }
        wrapped_time
    }

    /// Interpolate one frame without applying wrapping or range checks.
    fn get_audio_frame_at_fractional_index_internal(&self, in_index: f32, out_frame: &mut [T]) {
        if self.num_frames <= 0 || self.num_channels <= 0 {
            return;
        }
        let alpha = in_index % 1.0;
        let whole_this_index = in_index.floor() as i32;
        let mut whole_next_index = whole_this_index + 1;
        if whole_next_index == self.num_frames {
            whole_next_index = 0;
        }
        let num_channels = self.num_channels as usize;
        let this_base = whole_this_index.max(0) as usize * num_channels;
        let next_base = whole_next_index.max(0) as usize * num_channels;
        for (channel, out_sample) in out_frame.iter_mut().enumerate().take(num_channels) {
            let sample_a = self
                .raw_pcm_data
                .get(this_base + channel)
                .copied()
                .map(TSampleBufferValue::to_interpolated)
                .unwrap_or(0.0);
            let sample_b = self
                .raw_pcm_data
                .get(next_base + channel)
                .copied()
                .map(TSampleBufferValue::to_interpolated)
                .unwrap_or(0.0);
            *out_sample = T::from_interpolated(sample_a + (sample_b - sample_a) * alpha);
        }
    }
}

/// Round a positive frame count up to the next power of two.
fn round_up_to_power_of_two(value: i32) -> i32 {
    if value <= 1 {
        return value.max(0);
    }
    (value as u32).next_power_of_two() as i32
}
