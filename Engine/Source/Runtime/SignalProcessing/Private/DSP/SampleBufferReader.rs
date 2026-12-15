use crate::dsp;
use crate::dsp::FLinearEase;

/// Seek origin used by the sample buffer reader.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ESeekType {
    FromBeginning,
    FromCurrentPosition,
    FromEnd,
}

/// Linear interpolating reader for a loaded 16-bit PCM sample buffer.
pub struct FSampleBufferReader {
    buffer: Vec<i16>,
    buffer_num_samples: i32,
    buffer_num_frames: i32,
    buffer_sample_rate: i32,
    buffer_num_channels: i32,
    fade_frames: i32,
    fade_value: f32,
    device_sample_rate: f32,
    base_pitch: f32,
    pitch_scale: f32,
    pitch: FLinearEase,
    current_frame_index: i32,
    next_frame_index: i32,
    alpha_lerp: f64,
    current_buffer_frame_index_interpolated: f64,
    playback_progress: f32,
    scrub_anchor_frame: f64,
    scrub_min_frame: f64,
    scrub_max_frame: f64,
    scrub_width_frames: f64,
    current_seek_time: f32,
    current_scrub_width_sec: f32,
    current_seek_type: ESeekType,
    b_wrap: bool,
    b_is_scrub_mode: bool,
    b_is_finished: bool,
}

impl Default for FSampleBufferReader {
    /// Create a reader with the engine default state.
    fn default() -> Self {
        Self {
            buffer: Vec::new(),
            buffer_num_samples: 0,
            buffer_num_frames: 0,
            buffer_sample_rate: 0,
            buffer_num_channels: 0,
            fade_frames: 512,
            fade_value: 0.0,
            device_sample_rate: 0.0,
            base_pitch: 1.0,
            pitch_scale: 1.0,
            pitch: FLinearEase::new(),
            current_frame_index: 0,
            next_frame_index: 0,
            alpha_lerp: 0.0,
            current_buffer_frame_index_interpolated: 0.0,
            playback_progress: 0.0,
            scrub_anchor_frame: 0.0,
            scrub_min_frame: 0.0,
            scrub_max_frame: 0.0,
            scrub_width_frames: 0.0,
            current_seek_time: 0.0,
            current_scrub_width_sec: 0.0,
            current_seek_type: ESeekType::FromBeginning,
            b_wrap: false,
            b_is_scrub_mode: false,
            b_is_finished: false,
        }
    }
}

impl FSampleBufferReader {
    /// Create a reader with the engine default state.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initialize the reader for an output device sample rate.
    pub fn init(&mut self, in_sample_rate: i32) {
        self.device_sample_rate = in_sample_rate as f32;
        self.buffer.clear();
        self.buffer_num_samples = 0;
        self.buffer_num_frames = 0;
        self.buffer_sample_rate = 0;
        self.buffer_num_channels = 0;
        self.current_frame_index = 0;
        self.next_frame_index = 0;
        self.alpha_lerp = 0.0;
        self.pitch.init(self.device_sample_rate);
        self.pitch.set_value(1.0, 0.0);
        self.base_pitch = 1.0;
        self.b_is_finished = false;
        self.current_buffer_frame_index_interpolated = 0.0;
        self.scrub_anchor_frame = 0.0;
        self.scrub_min_frame = 0.0;
        self.scrub_max_frame = 0.0;
        self.b_is_scrub_mode = false;
        self.scrub_width_frames = 0.1 * self.device_sample_rate as f64;
        self.playback_progress = 0.0;
    }

    /// Install an interleaved 16-bit PCM buffer.
    pub fn set_buffer(
        &mut self,
        in_buffer: &[i16],
        in_num_channels: i32,
        in_buffer_sample_rate: i32,
    ) {
        self.init(in_buffer_sample_rate);
        self.buffer = in_buffer.to_vec();
        self.buffer_num_samples = in_buffer.len() as i32;
        self.buffer_num_channels = in_num_channels.max(1);
        self.buffer_sample_rate = in_buffer_sample_rate;
        self.buffer_num_frames = self.buffer_num_samples / self.buffer_num_channels;
        self.base_pitch = self.buffer_sample_rate as f32 / self.device_sample_rate;
        self.pitch
            .set_value_interrupt(self.pitch_scale * self.base_pitch);
        self.b_is_finished = false;
        self.update_scrub_min_and_max();
    }

    /// Clear the reader's buffer.
    pub fn clear_buffer(&mut self) {
        self.buffer.clear();
        self.buffer_num_samples = 0;
        self.buffer_num_channels = 0;
        self.buffer_sample_rate = 0;
        self.buffer_num_frames = 0;
    }

    /// Return whether the reader currently holds a buffer.
    pub fn has_buffer(&self) -> bool {
        !self.buffer.is_empty()
    }

    /// Return the buffer channel count.
    pub fn get_num_channels(&self) -> i32 {
        self.buffer_num_channels
    }

    /// Return the buffer frame count.
    pub fn get_num_frames(&self) -> i32 {
        self.buffer_num_frames
    }

    /// Return the current playback progress in seconds.
    pub fn get_playback_progress(&self) -> f32 {
        self.playback_progress
    }

    /// Seek the buffer to a time using the requested origin and wrap mode.
    pub fn seek_time(&mut self, in_time_sec: f32, in_seek_type: ESeekType, b_wrap: bool) {
        self.current_seek_time = in_time_sec;
        self.current_seek_type = in_seek_type;
        self.b_wrap = b_wrap;
        self.update_seek_frame();
        if self.b_is_scrub_mode {
            self.update_scrub_min_and_max();
        }
    }

    /// Set the pitch scale and interpolation time.
    pub fn set_pitch(&mut self, in_pitch: f32, interpolation_time_sec: f32) {
        self.pitch_scale = in_pitch;
        self.pitch
            .set_value(self.pitch_scale * self.base_pitch, interpolation_time_sec);
    }

    /// Toggle scrub mode.
    pub fn set_scrub_mode(&mut self, b_in_is_scrub_mode: bool) {
        self.b_is_scrub_mode = b_in_is_scrub_mode;
        self.scrub_anchor_frame = self.current_buffer_frame_index_interpolated;
        self.update_scrub_min_and_max();
    }

    /// Set the scrub window width in seconds.
    pub fn set_scrub_time_width(&mut self, in_scrub_time_width_sec: f32) {
        self.current_scrub_width_sec = in_scrub_time_width_sec;
        self.update_scrub_min_and_max();
    }

    /// Generate interleaved output frames from the buffer.
    pub fn generate(
        &mut self,
        out_audio_buffer: &mut [f32],
        num_frames: i32,
        out_channels: i32,
        b_in_wrap: bool,
    ) -> bool {
        let num_samples = num_frames.max(0) as usize * out_channels.max(0) as usize;
        assert!(
            out_audio_buffer.len() >= num_samples,
            "Sample buffer reader output is too short"
        );
        if !self.has_buffer() || self.b_is_finished {
            out_audio_buffer[..num_samples].fill(0.0);
            return false;
        }
        let _b_do_wrap = b_in_wrap || self.b_is_scrub_mode;
        let mut out_sample_index = 0usize;
        for _ in 0..num_frames.max(0) {
            if self.b_is_finished {
                break;
            }
            let mut current_pitch = self.pitch.get_next_value();
            if dsp::is_nearly_zero(current_pitch) {
                current_pitch = dsp::SMALL_NUMBER;
            }
            if current_pitch > 0.0 {
                self.current_frame_index =
                    self.current_buffer_frame_index_interpolated.floor() as i32;
                self.next_frame_index = self.current_frame_index + 1;
                self.alpha_lerp =
                    self.current_buffer_frame_index_interpolated - self.current_frame_index as f64;
                if !self.b_is_scrub_mode
                    && !self.b_wrap
                    && self.next_frame_index >= self.buffer_num_frames
                {
                    self.b_is_finished = true;
                }
            } else {
                self.current_frame_index =
                    self.current_buffer_frame_index_interpolated.ceil() as i32;
                self.next_frame_index = self.current_frame_index - 1;
                self.alpha_lerp =
                    self.current_frame_index as f64 - self.current_buffer_frame_index_interpolated;
                if !self.b_is_scrub_mode && !self.b_wrap && self.next_frame_index < 0 {
                    self.b_is_finished = true;
                }
            }
            if !self.b_is_finished {
                if self.b_wrap || self.b_is_scrub_mode {
                    let mut min_wrap_frame = 0i32;
                    let mut max_wrap_frame = self.buffer_num_frames;
                    if self.b_is_scrub_mode {
                        min_wrap_frame = self.scrub_min_frame as i32;
                        max_wrap_frame = self.scrub_max_frame as i32;
                    }
                    if current_pitch > 0.0 && self.next_frame_index >= max_wrap_frame {
                        self.next_frame_index = min_wrap_frame;
                        self.current_frame_index = max_wrap_frame - 1;
                        self.current_buffer_frame_index_interpolated =
                            self.current_buffer_frame_index_interpolated % 1.0
                                + self.next_frame_index as f64;
                    } else if self.next_frame_index < min_wrap_frame {
                        self.next_frame_index = max_wrap_frame - 1;
                        self.current_frame_index = min_wrap_frame;
                        self.current_buffer_frame_index_interpolated =
                            self.current_buffer_frame_index_interpolated % 1.0
                                + self.next_frame_index as f64;
                    }
                    self.current_frame_index =
                        self.current_buffer_frame_index_interpolated.ceil() as i32;
                    self.next_frame_index = self.current_frame_index - 1;
                    self.alpha_lerp = self.current_frame_index as f64
                        - self.current_buffer_frame_index_interpolated;
                    self.fade_value = 1.0;
                    let max_fade_in_frame = min_wrap_frame + self.fade_frames;
                    if self.current_frame_index >= min_wrap_frame
                        && self.current_frame_index < max_fade_in_frame
                    {
                        self.fade_value = (self.current_frame_index - min_wrap_frame) as f32
                            / self.fade_frames as f32;
                    } else if self.current_frame_index >= max_wrap_frame - self.fade_frames
                        && self.current_frame_index < max_wrap_frame
                    {
                        self.fade_value = 1.0
                            - (self.current_frame_index - (max_wrap_frame - self.fade_frames))
                                as f32
                                / self.fade_frames as f32;
                    }
                } else {
                    self.fade_value = 1.0;
                }
                if out_channels == self.buffer_num_channels {
                    for channel in 0..self.buffer_num_channels {
                        let sample = self.get_sample_value_for_channel(channel);
                        out_audio_buffer[out_sample_index] = self.fade_value * sample;
                        out_sample_index += 1;
                    }
                } else if out_channels == 1 && self.buffer_num_channels == 2 {
                    let left = self.fade_value * self.get_sample_value_for_channel(0);
                    let right = self.fade_value * self.get_sample_value_for_channel(1);
                    out_audio_buffer[out_sample_index] = 0.5 * (left + right);
                    out_sample_index += 1;
                } else if out_channels == 2 && self.buffer_num_channels == 1 {
                    let sample = self.fade_value * self.get_sample_value_for_channel(0);
                    out_audio_buffer[out_sample_index] = 0.5 * sample;
                    out_sample_index += 1;
                    out_audio_buffer[out_sample_index] = 0.5 * sample;
                    out_sample_index += 1;
                }
                self.current_buffer_frame_index_interpolated += current_pitch as f64;
            }
        }
        if out_sample_index < num_samples {
            out_audio_buffer[out_sample_index..num_samples].fill(0.0);
        }
        self.b_is_finished
    }

    /// Update the interpolated frame position for the current seek request.
    fn update_seek_frame(&mut self) {
        if self.has_buffer() {
            if self.buffer_num_channels <= 0 || self.buffer_num_frames <= 0 {
                return;
            }
            let current_seek_frame = self.buffer_sample_rate as f32 * self.current_seek_time;
            if self.current_seek_type == ESeekType::FromBeginning {
                self.current_buffer_frame_index_interpolated = current_seek_frame as f64;
            } else if self.current_seek_type == ESeekType::FromEnd {
                self.current_buffer_frame_index_interpolated =
                    (self.buffer_num_frames as f32 - current_seek_frame - 1.0) as f64;
            } else {
                self.current_buffer_frame_index_interpolated += current_seek_frame as f64;
            }
            if self.b_wrap {
                let num_frames = self.buffer_num_frames as f64;
                while self.current_buffer_frame_index_interpolated >= num_frames {
                    self.current_buffer_frame_index_interpolated -= num_frames;
                }
                while self.current_buffer_frame_index_interpolated < 0.0 {
                    self.current_buffer_frame_index_interpolated += num_frames;
                }
            } else {
                self.current_buffer_frame_index_interpolated = self
                    .current_buffer_frame_index_interpolated
                    .clamp(0.0, self.buffer_num_frames as f64);
            }
        }
        self.scrub_anchor_frame = self.current_buffer_frame_index_interpolated;
    }

    /// Recompute scrub bounds from the anchor and width.
    fn update_scrub_min_and_max(&mut self) {
        self.update_seek_frame();
        if self.buffer_num_frames > 0 {
            self.scrub_width_frames =
                self.device_sample_rate as f64 * f64::from(self.current_scrub_width_sec.max(0.001));
            self.scrub_width_frames = self
                .scrub_width_frames
                .min((self.buffer_num_frames - 1) as f64);
            self.scrub_width_frames = self.scrub_width_frames.max(2.0 * self.fade_frames as f64);
            self.scrub_min_frame = self.scrub_anchor_frame - 0.5 * self.scrub_width_frames;
            self.scrub_max_frame = self.scrub_anchor_frame + 0.5 * self.scrub_width_frames;
        }
    }

    /// Read one 16-bit sample as normalized audio.
    fn get_sample_value(&self, sample_index: i32) -> f32 {
        if sample_index < 0 || sample_index >= self.buffer_num_samples {
            return 0.0;
        }
        self.buffer
            .get(sample_index as usize)
            .copied()
            .map(|sample| sample as f32 / 32767.0)
            .unwrap_or(0.0)
    }

    /// Read and interpolate one channel at the current frame pair.
    fn get_sample_value_for_channel(&mut self, channel: i32) -> f32 {
        if self.buffer.is_empty() {
            return 0.0;
        }
        let wrapped_current = wrap_index(self.current_frame_index, self.buffer_num_frames);
        let wrapped_next = wrap_index(self.next_frame_index, self.buffer_num_frames);
        self.playback_progress = wrapped_current as f32 / self.buffer_sample_rate as f32;
        let current_index = self.buffer_num_channels * wrapped_current + channel;
        let next_index = self.buffer_num_channels * wrapped_next + channel;
        let current_value = self.get_sample_value(current_index);
        let next_value = self.get_sample_value(next_index);
        dsp::lerp(current_value, next_value, self.alpha_lerp as f32)
    }
}

/// Wrap an index into the buffer's frame range.
fn wrap_index(value: i32, max: i32) -> i32 {
    if max <= 0 {
        return 0;
    }
    if value < 0 {
        value + max
    } else if value >= max {
        value - max
    } else {
        value
    }
}
