use crate::delay::FDelay;
use crate::dsp;
use crate::filter::{EBiquadFilter, FBiquadFilter};

/// The stereo delay routing mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EStereoDelayMode {
    Normal,
    Cross,
    PingPong,
}

/// A stereo delay effect with optional biquad filtering and feedback routing.
pub struct FDelayStereo {
    delays: Vec<FDelay>,
    biquad_filters: Vec<FBiquadFilter>,
    delay_mode: EStereoDelayMode,
    delay_time_msec: f32,
    feedback: f32,
    delay_ratio: f32,
    wet_level: f32,
    dry_level: f32,
    filter_freq: f32,
    filter_q: f32,
    filter_type: EBiquadFilter,
    num_channels: usize,
    is_init: bool,
    is_filter_enabled: bool,
}

impl Default for FDelayStereo {
    /// Create a stereo delay with unity dry level and bypassed filtering.
    fn default() -> Self {
        Self {
            delays: Vec::new(),
            biquad_filters: Vec::new(),
            delay_mode: EStereoDelayMode::Normal,
            delay_time_msec: 0.0,
            feedback: 0.0,
            delay_ratio: 0.0,
            wet_level: 0.0,
            dry_level: 1.0,
            filter_freq: 20000.0,
            filter_q: 2.0,
            filter_type: EBiquadFilter::Lowpass,
            num_channels: 0,
            is_init: true,
            is_filter_enabled: false,
        }
    }
}

impl FDelayStereo {
    /// Create a stereo delay with unity dry level and bypassed filtering.
    pub fn new() -> Self {
        Self::default()
    }

    /// Change the routing mode.
    pub fn set_mode(&mut self, mode: EStereoDelayMode) {
        self.delay_mode = mode;
    }

    /// Return the current routing mode.
    pub fn get_mode(&self) -> EStereoDelayMode {
        self.delay_mode
    }

    /// Set the delay time in milliseconds and update the delay lines.
    pub fn set_delay_time_msec(&mut self, delay_time_msec: f32) {
        self.delay_time_msec = delay_time_msec;
        self.update_delays();
    }

    /// Set the feedback amount, clamped to zero through one.
    pub fn set_feedback(&mut self, feedback: f32) {
        self.feedback = dsp::clamp(feedback, 0.0, 1.0);
    }

    /// Set the left-right delay ratio, clamped to minus one through one.
    pub fn set_delay_ratio(&mut self, delay_ratio: f32) {
        self.delay_ratio = dsp::clamp(delay_ratio, -1.0, 1.0);
        self.update_delays();
    }

    /// Set the wet output level, clamped to zero through one.
    pub fn set_wet_level(&mut self, wet_level: f32) {
        self.wet_level = dsp::clamp(wet_level, 0.0, 1.0);
    }

    /// Set the dry output level, clamped to zero through one.
    pub fn set_dry_level(&mut self, dry_level: f32) {
        self.dry_level = dsp::clamp(dry_level, 0.0, 1.0);
    }

    /// Enable or bypass the feedback biquad filter.
    pub fn set_filter_enabled(&mut self, enabled: bool) {
        self.is_filter_enabled = enabled;
    }

    /// Set the feedback filter shape, cutoff and quality.
    pub fn set_filter_settings(
        &mut self,
        filter_type: EBiquadFilter,
        cutoff_frequency: f32,
        q: f32,
    ) {
        self.filter_freq = cutoff_frequency;
        self.filter_q = q;
        let bandwidth = dsp::get_bandwidth_from_q(self.filter_q);
        for filter in &mut self.biquad_filters {
            filter.set_params(filter_type, cutoff_frequency, bandwidth, 0.0);
        }
    }

    /// Initialize per-channel delay lines and biquad filters.
    pub fn init(&mut self, sample_rate: f32, num_channels: usize, delay_length_sec: f32) {
        self.num_channels = num_channels;
        for _ in 0..num_channels {
            let mut delay = FDelay::new();
            delay.init(sample_rate, 2.0 * delay_length_sec);
            self.delays.push(delay);
            let mut filter = FBiquadFilter::new();
            filter.init(
                sample_rate,
                1,
                self.filter_type,
                self.filter_freq,
                dsp::get_bandwidth_from_q(self.filter_q),
                0.0,
            );
            self.biquad_filters.push(filter);
        }
        self.reset();
    }

    /// Reset every delay line and mark the initial delay state.
    pub fn reset(&mut self) {
        self.is_init = true;
        for delay in &mut self.delays {
            delay.reset();
        }
    }

    /// Push the current delay time and ratio into the delay lines.
    fn update_delays(&mut self) {
        let is_init = self.is_init;
        let delay_time = self.delay_time_msec;
        let delay_ratio = self.delay_ratio;
        if self.num_channels == 1 {
            if let Some(delay) = self.delays.get_mut(0) {
                delay.set_eased_delay_msec(delay_time * (1.0 + delay_ratio), is_init);
            }
        } else {
            if let Some(delay) = self.delays.get_mut(0) {
                delay.set_eased_delay_msec(delay_time * (1.0 + delay_ratio), is_init);
            }
            if let Some(delay) = self.delays.get_mut(1) {
                delay.set_eased_delay_msec(delay_time * (1.0 - delay_ratio), is_init);
            }
        }
    }

    /// Process one interleaved frame through the stereo delay.
    pub fn process_audio_frame(&mut self, input_frame: &[f32], output_frame: &mut [f32]) {
        self.is_init = false;
        if self.num_channels == 1 {
            let delay_out = self.delays[0].read();
            let mut delay_in = input_frame[0] + delay_out * self.feedback;
            if self.is_filter_enabled {
                let mut frame = [delay_in];
                self.biquad_filters[0].process_audio_frame_in_place(&mut frame);
                delay_in = frame[0];
            }
            let delay_out = self.delays[0].process_audio_sample(delay_in);
            output_frame[0] = self.dry_level * input_frame[0] + self.wet_level * delay_out;
            return;
        }
        let left_delay_out = self.delays[0].read();
        let right_delay_out = self.delays[1].read();
        let (mut left_delay_in, mut right_delay_in) = match self.delay_mode {
            EStereoDelayMode::Normal => (
                input_frame[0] + left_delay_out * self.feedback,
                input_frame[1] + right_delay_out * self.feedback,
            ),
            EStereoDelayMode::Cross => (
                input_frame[1] + left_delay_out * self.feedback,
                input_frame[0] + right_delay_out * self.feedback,
            ),
            EStereoDelayMode::PingPong => (
                input_frame[1] + right_delay_out * self.feedback,
                input_frame[0] + left_delay_out * self.feedback,
            ),
        };
        if self.is_filter_enabled {
            let mut left_frame = [left_delay_in];
            self.biquad_filters[0].process_audio_frame_in_place(&mut left_frame);
            left_delay_in = left_frame[0];
            let mut right_frame = [right_delay_in];
            self.biquad_filters[1].process_audio_frame_in_place(&mut right_frame);
            right_delay_in = right_frame[0];
        }
        let wet_left = self.delays[0].process_audio_sample(left_delay_in);
        let wet_right = self.delays[1].process_audio_sample(right_delay_in);
        output_frame[0] = self.dry_level * input_frame[0] + self.wet_level * wet_left;
        output_frame[1] = self.dry_level * input_frame[1] + self.wet_level * wet_right;
    }

    /// Process an interleaved buffer through the stereo delay.
    pub fn process_audio(&mut self, input_buffer: &[f32], output_buffer: &mut [f32]) {
        self.is_init = false;
        let num_channels = self.num_channels;
        let num_samples = input_buffer.len();
        if num_channels == 1 {
            if self.is_filter_enabled {
                for sample_index in 0..num_samples {
                    let delay_out = self.delays[0].read();
                    let mut delay_in = input_buffer[sample_index] + delay_out * self.feedback;
                    let mut frame = [delay_in];
                    self.biquad_filters[0].process_audio_frame_in_place(&mut frame);
                    delay_in = frame[0];
                    let delay_out = self.delays[0].process_audio_sample(delay_in);
                    output_buffer[sample_index] =
                        self.dry_level * input_buffer[sample_index] + self.wet_level * delay_out;
                }
            } else {
                for sample_index in 0..num_samples {
                    let delay_out = self.delays[0].read();
                    let delay_in = input_buffer[sample_index] + delay_out * self.feedback;
                    let delay_out = self.delays[0].process_audio_sample(delay_in);
                    output_buffer[sample_index] =
                        self.dry_level * input_buffer[sample_index] + self.wet_level * delay_out;
                }
            }
            return;
        }
        let mut sample_index = 0;
        while sample_index + 1 < num_samples {
            let left_delay_out = self.delays[0].read();
            let right_delay_out = self.delays[1].read();
            let (mut left_delay_in, mut right_delay_in) = match self.delay_mode {
                EStereoDelayMode::Normal => (
                    input_buffer[sample_index] + left_delay_out * self.feedback,
                    input_buffer[sample_index + 1] + right_delay_out * self.feedback,
                ),
                EStereoDelayMode::Cross => (
                    input_buffer[sample_index + 1] + left_delay_out * self.feedback,
                    input_buffer[sample_index] + right_delay_out * self.feedback,
                ),
                EStereoDelayMode::PingPong => (
                    input_buffer[sample_index + 1] + right_delay_out * self.feedback,
                    input_buffer[sample_index] + left_delay_out * self.feedback,
                ),
            };
            if self.is_filter_enabled {
                let mut left_frame = [left_delay_in];
                self.biquad_filters[0].process_audio_frame_in_place(&mut left_frame);
                left_delay_in = left_frame[0];
                let mut right_frame = [right_delay_in];
                self.biquad_filters[1].process_audio_frame_in_place(&mut right_frame);
                right_delay_in = right_frame[0];
            }
            let wet_left = self.delays[0].process_audio_sample(left_delay_in);
            let wet_right = self.delays[1].process_audio_sample(right_delay_in);
            output_buffer[sample_index] =
                self.dry_level * input_buffer[sample_index] + self.wet_level * wet_left;
            output_buffer[sample_index + 1] =
                self.dry_level * input_buffer[sample_index + 1] + self.wet_level * wet_right;
            sample_index += self.num_channels;
        }
    }
}
