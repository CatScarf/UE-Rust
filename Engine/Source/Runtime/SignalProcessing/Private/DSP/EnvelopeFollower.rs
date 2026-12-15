#![allow(clippy::excessive_precision)]
use crate::float_array_math;
use std::collections::VecDeque;

const ANALOG_TIME_CONSTANT: f32 = 1.00239343;
const DIGITAL_TIME_CONSTANT: f32 = 4.60517019;
const TRUE_PEAK_PHASE_COUNT: usize = 4;
const TRUE_PEAK_COEFFICIENTS: [f32; 48] = [
    0.0017089843750,
    -0.0291748046875,
    -0.0189208984375,
    -0.0083007812500,
    0.0109863281250,
    0.0292968750000,
    0.0330810546875,
    0.0148925781250,
    -0.0196533203125,
    -0.0517578125000,
    -0.0582275390625,
    -0.0266113281250,
    0.0332031250000,
    0.0891113281250,
    0.1015625000000,
    0.0476074218750,
    -0.0594482421875,
    -0.1665039062500,
    -0.2003173828125,
    -0.1022949218750,
    0.1373291015625,
    0.4650878906250,
    0.7797851562500,
    0.9721679687500,
    0.9721679687500,
    0.7797851562500,
    0.4650878906250,
    0.1373291015625,
    -0.1022949218750,
    -0.2003173828125,
    -0.1665039062500,
    -0.0594482421875,
    0.0476074218750,
    0.1015625000000,
    0.0891113281250,
    0.0332031250000,
    -0.0266113281250,
    -0.0582275390625,
    -0.0517578125000,
    -0.0196533203125,
    0.0148925781250,
    0.0330810546875,
    0.0292968750000,
    0.0109863281250,
    -0.0083007812500,
    -0.0189208984375,
    -0.0291748046875,
    0.0017089843750,
];
const TRUE_PEAK_HISTORY_SIZE: usize = 16;
const TRUE_PEAK_HISTORY_MASK: u32 = 15;

/// Envelope detection modes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EPeakMode {
    MeanSquared,
    RootMeanSquared,
    Peak,
    TruePeak,
    Count,
}

impl Default for EPeakMode {
    /// Use peak detection by default.
    fn default() -> Self {
        Self::Peak
    }
}

/// Converts attack and release times into smoothing sample factors.
pub struct FAttackRelease {
    sample_rate: f32,
    attack_time_samples: f32,
    attack_time_msec: f32,
    release_time_samples: f32,
    release_time_msec: f32,
    is_analog: bool,
}

impl FAttackRelease {
    /// Construct attack and release timing from the requested parameters.
    pub fn new(
        sample_rate: f32,
        attack_time_msec: f32,
        release_time_msec: f32,
        is_analog: bool,
    ) -> Self {
        let mut timing = Self {
            sample_rate: if sample_rate > 0.0 {
                sample_rate
            } else {
                48000.0
            },
            attack_time_samples: 1.0,
            attack_time_msec: 0.0,
            release_time_samples: 1.0,
            release_time_msec: 0.0,
            is_analog,
        };
        timing.set_attack_time(attack_time_msec);
        timing.set_release_time(release_time_msec);
        timing
    }

    /// Change the sample rate and recompute timing factors.
    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        if sample_rate > 0.0 {
            self.sample_rate = sample_rate;
            self.set_attack_time(self.attack_time_msec);
            self.set_release_time(self.release_time_msec);
        }
    }

    /// Select analog or digital time constants and recompute timing factors.
    pub fn set_analog(&mut self, is_analog: bool) {
        self.is_analog = is_analog;
        self.set_attack_time(self.attack_time_msec);
        self.set_release_time(self.release_time_msec);
    }

    /// Set the attack time in milliseconds.
    pub fn set_attack_time(&mut self, attack_time_msec: f32) {
        self.attack_time_msec = attack_time_msec;
        if self.attack_time_msec > 0.0 {
            let time_constant = if self.is_analog {
                ANALOG_TIME_CONSTANT
            } else {
                DIGITAL_TIME_CONSTANT
            };
            self.attack_time_samples =
                (-1000.0 * time_constant / (self.attack_time_msec * self.sample_rate)).exp();
        } else {
            self.attack_time_samples = 0.0;
        }
    }

    /// Set the release time in milliseconds.
    pub fn set_release_time(&mut self, release_time_msec: f32) {
        self.release_time_msec = release_time_msec;
        if self.release_time_msec > 0.0 {
            let time_constant = if self.is_analog {
                ANALOG_TIME_CONSTANT
            } else {
                DIGITAL_TIME_CONSTANT
            };
            self.release_time_samples =
                (-1000.0 * time_constant / (self.release_time_msec * self.sample_rate)).exp();
        } else {
            self.release_time_samples = 0.0;
        }
    }

    /// Return whether analog time constants are enabled.
    pub fn get_analog(&self) -> bool {
        self.is_analog
    }

    /// Return the attack time factor in samples.
    pub fn get_attack_time_samples(&self) -> f32 {
        self.attack_time_samples
    }

    /// Return the release time factor in samples.
    pub fn get_release_time_samples(&self) -> f32 {
        self.release_time_samples
    }

    /// Return the attack time in milliseconds.
    pub fn get_attack_time_msec(&self) -> f32 {
        self.attack_time_msec
    }

    /// Return the release time in milliseconds.
    pub fn get_release_time_msec(&self) -> f32 {
        self.release_time_msec
    }

    /// Return the configured sample rate.
    pub fn get_sample_rate(&self) -> f32 {
        self.sample_rate
    }
}

/// Smooths an interleaved signal with per-channel attack and release states.
pub struct FAttackReleaseSmoother {
    attack_release: FAttackRelease,
    num_channels: usize,
    prior_envelope_values: Vec<f32>,
}

impl FAttackReleaseSmoother {
    /// Construct a smoother for the requested channel count.
    pub fn new(
        sample_rate: f32,
        num_channels: usize,
        attack_time_msec: f32,
        release_time_msec: f32,
        is_analog: bool,
    ) -> Self {
        let mut smoother = Self {
            attack_release: FAttackRelease::new(
                sample_rate,
                attack_time_msec,
                release_time_msec,
                is_analog,
            ),
            num_channels: 0,
            prior_envelope_values: Vec::new(),
        };
        smoother.set_num_channels(num_channels);
        smoother
    }

    /// Smooth one sample with the attack and release factors.
    fn smooth_sample(
        sample: f32,
        prior_smoothed_sample: f32,
        attack_samples: f32,
        release_samples: f32,
    ) -> f32 {
        let value = prior_smoothed_sample;
        let diff = value - sample;
        if value <= sample {
            attack_samples * diff + sample
        } else {
            release_samples * diff + sample
        }
    }

    /// Smooth interleaved input and update the final channel values.
    pub fn process_audio(&mut self, in_buffer: &[f32], num_frames: usize) {
        if num_frames == 0 || self.num_channels == 0 {
            return;
        }
        let num_samples = num_frames * self.num_channels;
        let attack_samples = self.attack_release.get_attack_time_samples();
        let release_samples = self.attack_release.get_release_time_samples();
        for channel in 0..self.num_channels {
            let mut envelope_value = self.prior_envelope_values[channel];
            let mut position = channel;
            while position < num_samples {
                envelope_value = Self::smooth_sample(
                    in_buffer[position],
                    envelope_value,
                    attack_samples,
                    release_samples,
                );
                position += self.num_channels;
            }
            self.prior_envelope_values[channel] = envelope_value;
        }
    }

    /// Smooth interleaved input into an output buffer.
    pub fn process_audio_out(
        &mut self,
        in_buffer: &[f32],
        num_frames: usize,
        out_buffer: &mut [f32],
    ) {
        if num_frames == 0 || self.num_channels == 0 {
            return;
        }
        let num_samples = num_frames * self.num_channels;
        let attack_samples = self.attack_release.get_attack_time_samples();
        let release_samples = self.attack_release.get_release_time_samples();
        for channel in 0..self.num_channels {
            let mut envelope_value = self.prior_envelope_values[channel];
            let mut position = channel;
            while position < num_samples {
                envelope_value = Self::smooth_sample(
                    in_buffer[position],
                    envelope_value,
                    attack_samples,
                    release_samples,
                );
                out_buffer[position] = envelope_value;
                position += self.num_channels;
            }
            self.prior_envelope_values[channel] = envelope_value;
        }
    }

    /// Return the latest smoothed value per channel.
    pub fn get_envelope_values(&self) -> &[f32] {
        &self.prior_envelope_values
    }

    /// Change the channel count and clear the prior envelope values.
    pub fn set_num_channels(&mut self, num_channels: usize) {
        if num_channels != self.num_channels {
            self.prior_envelope_values.clear();
            if num_channels > 0 {
                self.prior_envelope_values.resize(num_channels, 0.0);
            }
            self.num_channels = num_channels;
        }
    }

    /// Clear the prior envelope values.
    pub fn reset(&mut self) {
        if self.num_channels > 0 {
            self.prior_envelope_values.fill(0.0);
        }
    }

    /// Return the attack time in milliseconds.
    pub fn get_attack_time_msec(&self) -> f32 {
        self.attack_release.get_attack_time_msec()
    }

    /// Return the release time in milliseconds.
    pub fn get_release_time_msec(&self) -> f32 {
        self.attack_release.get_release_time_msec()
    }

    /// Return whether analog time constants are enabled.
    pub fn get_analog(&self) -> bool {
        self.attack_release.get_analog()
    }

    /// Return the configured sample rate.
    pub fn get_sample_rate(&self) -> f32 {
        self.attack_release.get_sample_rate()
    }

    /// Change the attack time in milliseconds.
    pub fn set_attack_time(&mut self, attack_time_msec: f32) {
        self.attack_release.set_attack_time(attack_time_msec);
    }

    /// Change the release time in milliseconds.
    pub fn set_release_time(&mut self, release_time_msec: f32) {
        self.attack_release.set_release_time(release_time_msec);
    }

    /// Change the analog/digital time constant mode.
    pub fn set_analog(&mut self, is_analog: bool) {
        self.attack_release.set_analog(is_analog);
    }
}

/// Computes mean-squared values with a finite impulse response sliding window.
pub struct FMeanSquaredFIR {
    sample_rate: f32,
    num_channels: usize,
    window_time_frames: i32,
    window_time_samples: i32,
    norm_factor: f32,
    channel_values: Vec<f32>,
    history_squared: VecDeque<f32>,
}

impl FMeanSquaredFIR {
    /// Construct a sliding-window mean-squared processor.
    pub fn new(sample_rate: f32, num_channels: usize, window_time_msec: f32) -> Self {
        let mut processor = Self {
            sample_rate: if sample_rate > 0.0 {
                sample_rate
            } else {
                48000.0
            },
            num_channels,
            window_time_frames: 0,
            window_time_samples: 256,
            norm_factor: 1.0,
            channel_values: Vec::new(),
            history_squared: VecDeque::new(),
        };
        if num_channels > 0 {
            processor.channel_values = vec![0.0; num_channels];
        }
        processor.set_window_size(window_time_msec);
        processor
    }

    /// Set the analysis window length in milliseconds.
    pub fn set_window_size(&mut self, window_time_msec: f32) {
        if window_time_msec > 0.0 {
            let frames = (window_time_msec * 1000.0 / self.sample_rate).round() as i32;
            self.window_time_frames = frames.max(1);
            self.norm_factor = 1.0 / self.window_time_frames as f32;
            self.window_time_samples = self.window_time_frames * self.num_channels as i32;
        }
        self.reset();
    }

    /// Change the interleaved channel count and reset history.
    pub fn set_num_channels(&mut self, num_channels: usize) {
        if self.num_channels != num_channels {
            self.num_channels = num_channels;
            self.reset();
        }
    }

    /// Clear channel accumulators and pre-fill history with zeros.
    pub fn reset(&mut self) {
        if self.num_channels > 0 {
            self.channel_values = vec![0.0; self.num_channels];
            self.window_time_samples = self.window_time_frames * self.num_channels as i32;
            self.history_squared.clear();
            if self.window_time_samples > 0 {
                self.history_squared
                    .resize(self.window_time_samples as usize, 0.0);
            }
        }
    }

    /// Compute moving mean-squared values for an interleaved buffer.
    pub fn process_audio(&mut self, in_buffer: &[f32], num_frames: usize, out_buffer: &mut [f32]) {
        let num_samples = num_frames * self.num_channels;
        if num_samples > 0 {
            let mut squared_history = Vec::with_capacity(num_samples);
            let squared_input: Vec<f32> = in_buffer[..num_samples]
                .iter()
                .map(|sample| sample * sample)
                .collect();
            for value in &squared_input {
                self.history_squared.push_back(*value);
                if let Some(oldest) = self.history_squared.pop_front() {
                    squared_history.push(oldest);
                }
            }
            let num_channels = self.num_channels;
            for channel in 0..num_channels {
                let mut value = self.channel_values[channel];
                let mut sample_index = channel;
                while sample_index < num_samples {
                    value -= squared_history[sample_index];
                    value += squared_input[sample_index];
                    out_buffer[sample_index] = value * self.norm_factor;
                    sample_index += num_channels;
                }
                self.channel_values[channel] = value;
            }
        }
    }
}

/// Computes mean-squared values with an exponential infinite impulse response window.
pub struct FMeanSquaredIIR {
    sample_rate: f32,
    num_channels: usize,
    alpha: f32,
    beta: f32,
    channel_values: Vec<f32>,
}

impl FMeanSquaredIIR {
    /// Construct an exponential mean-squared processor.
    pub fn new(sample_rate: f32, num_channels: usize, window_time_msec: f32) -> Self {
        let mut processor = Self {
            sample_rate: if sample_rate > 0.0 {
                sample_rate
            } else {
                48000.0
            },
            num_channels: 0,
            alpha: 0.0,
            beta: 1.0,
            channel_values: Vec::new(),
        };
        processor.set_num_channels(num_channels);
        processor.set_window_size(window_time_msec);
        processor
    }

    /// Set the analysis window length in milliseconds.
    pub fn set_window_size(&mut self, window_time_msec: f32) {
        if window_time_msec > 0.0 {
            self.alpha = (-1000.0 / (self.sample_rate * window_time_msec)).exp();
            self.beta = 1.0 - self.alpha;
        }
        self.reset();
    }

    /// Change the interleaved channel count and reset accumulators.
    pub fn set_num_channels(&mut self, num_channels: usize) {
        if self.num_channels != num_channels {
            self.channel_values.clear();
            if num_channels > 0 {
                self.channel_values = vec![0.0; num_channels];
            }
            self.num_channels = num_channels;
        }
    }

    /// Clear all channel accumulators.
    pub fn reset(&mut self) {
        if self.num_channels > 0 {
            self.channel_values = vec![0.0; self.num_channels];
        }
    }

    /// Compute exponential mean-squared values for an interleaved buffer.
    pub fn process_audio(&mut self, in_buffer: &[f32], num_frames: usize, out_buffer: &mut [f32]) {
        let num_samples = num_frames * self.num_channels;
        float_array_math::array_square(&in_buffer[..num_samples], &mut out_buffer[..num_samples]);
        let alpha = self.alpha;
        let beta = self.beta;
        for channel in 0..self.num_channels {
            let mut value = self.channel_values[channel];
            let mut sample_index = channel;
            while sample_index < num_samples {
                value = beta * out_buffer[sample_index] + alpha * value;
                out_buffer[sample_index] = value;
                sample_index += self.num_channels;
            }
            self.channel_values[channel] = value;
        }
    }
}

/// Computes true-peak values with a polyphase interpolation filter.
pub struct FTruePeak {
    num_channels: usize,
    all_channel_signal_histories: Vec<f32>,
    history_position: u32,
}

impl FTruePeak {
    /// Construct a true-peak detector for a channel count.
    pub fn new(num_channels: usize) -> Self {
        let mut processor = Self {
            num_channels,
            all_channel_signal_histories: Vec::new(),
            history_position: 0,
        };
        if num_channels > 0 {
            processor.reset();
        }
        processor
    }

    /// Change the channel count and reset the signal histories.
    pub fn set_num_channels(&mut self, num_channels: usize) {
        if self.num_channels != num_channels {
            self.num_channels = num_channels;
            self.reset();
        }
    }

    /// Clear all channel signal histories.
    pub fn reset(&mut self) {
        self.all_channel_signal_histories
            .resize(self.num_channels * TRUE_PEAK_HISTORY_SIZE, 0.0);
        self.all_channel_signal_histories.fill(0.0);
        self.history_position = 0;
    }

    /// Compute true-peak values into an output buffer.
    pub fn process_audio(&mut self, in_buffer: &[f32], num_frames: usize, out_buffer: &mut [f32]) {
        self.process_audio_impl(in_buffer, num_frames, |sample_index, peak| {
            out_buffer[sample_index] = peak;
        });
    }

    /// Compute the largest true-peak value across all channels and frames.
    pub fn process_audio_max(&mut self, in_buffer: &[f32], num_frames: usize) -> f32 {
        let mut max_peak: f32 = 0.0;
        self.process_audio_impl(in_buffer, num_frames, |_sample_index, peak| {
            max_peak = max_peak.max(peak);
        });
        max_peak
    }

    /// Run the polyphase true-peak filter over interleaved input.
    fn process_audio_impl<F: FnMut(usize, f32)>(
        &mut self,
        in_buffer: &[f32],
        num_frames: usize,
        mut on_peak: F,
    ) {
        let num_channels = self.num_channels;
        if num_channels == 0 {
            return;
        }
        let num_samples = num_frames * num_channels;
        let mut prev_history_write_index = self.history_position;
        for channel_index in 0..num_channels {
            let channel_start = channel_index * TRUE_PEAK_HISTORY_SIZE;
            let mut prev = self.history_position;
            let mut sample_index = channel_index;
            while sample_index < num_samples {
                let input_sample = in_buffer[sample_index];
                let mut accumulators = [0.0f32; TRUE_PEAK_PHASE_COUNT];
                for lane in 0..TRUE_PEAK_PHASE_COUNT {
                    accumulators[lane] = input_sample * TRUE_PEAK_COEFFICIENTS[lane];
                }
                let mut history_read_index = prev;
                let mut coefficient_index = TRUE_PEAK_PHASE_COUNT;
                while coefficient_index < TRUE_PEAK_COEFFICIENTS.len() {
                    let history_sample = self.all_channel_signal_histories
                        [channel_start + history_read_index as usize];
                    for lane in 0..TRUE_PEAK_PHASE_COUNT {
                        accumulators[lane] +=
                            history_sample * TRUE_PEAK_COEFFICIENTS[coefficient_index + lane];
                    }
                    history_read_index =
                        history_read_index.wrapping_sub(1) & TRUE_PEAK_HISTORY_MASK;
                    coefficient_index += TRUE_PEAK_PHASE_COUNT;
                }
                let mut max_abs_value = 0.0f32;
                for value in accumulators {
                    max_abs_value = max_abs_value.max(value.abs());
                }
                on_peak(sample_index, input_sample.abs().max(max_abs_value));
                let history_write_index = (prev + 1) & TRUE_PEAK_HISTORY_MASK;
                self.all_channel_signal_histories[channel_start + history_write_index as usize] =
                    input_sample;
                prev = history_write_index;
                sample_index += num_channels;
            }
            prev_history_write_index = prev;
        }
        self.history_position = prev_history_write_index;
    }
}

/// Parameters for constructing an envelope follower.
#[derive(Clone)]
pub struct FEnvelopeFollowerInitParams {
    pub sample_rate: f32,
    pub num_channels: usize,
    pub attack_time_msec: f32,
    pub release_time_msec: f32,
    pub mode: EPeakMode,
    pub is_analog: bool,
    pub analysis_window_msec: f32,
}

impl Default for FEnvelopeFollowerInitParams {
    /// Create the UE default envelope follower parameters.
    fn default() -> Self {
        Self {
            sample_rate: 48000.0,
            num_channels: 1,
            attack_time_msec: 10.0,
            release_time_msec: 100.0,
            mode: EPeakMode::Peak,
            is_analog: true,
            analysis_window_msec: 5.0,
        }
    }
}

/// Follows signal amplitude with attack and release smoothing.
pub struct FEnvelopeFollower {
    work_buffer: Vec<f32>,
    mean_squared_processor: FMeanSquaredIIR,
    true_peak_processor: FTruePeak,
    smoother: FAttackReleaseSmoother,
    num_channels: usize,
    env_mode: EPeakMode,
}

impl Default for FEnvelopeFollower {
    /// Create an envelope follower with the default parameters.
    fn default() -> Self {
        let params = FEnvelopeFollowerInitParams::default();
        let true_peak_channels = if params.mode == EPeakMode::TruePeak {
            params.num_channels
        } else {
            0
        };
        Self {
            work_buffer: Vec::new(),
            mean_squared_processor: FMeanSquaredIIR::new(
                params.sample_rate,
                params.num_channels,
                params.analysis_window_msec,
            ),
            true_peak_processor: FTruePeak::new(true_peak_channels),
            smoother: FAttackReleaseSmoother::new(
                params.sample_rate,
                params.num_channels,
                params.attack_time_msec,
                params.release_time_msec,
                params.is_analog,
            ),
            num_channels: params.num_channels,
            env_mode: params.mode,
        }
    }
}

impl FEnvelopeFollower {
    /// Create an envelope follower with the default parameters.
    pub fn new() -> Self {
        Self::default()
    }

    /// Create an envelope follower from explicit parameters.
    pub fn with_params(params: &FEnvelopeFollowerInitParams) -> Self {
        let true_peak_channels = if params.mode == EPeakMode::TruePeak {
            params.num_channels
        } else {
            0
        };
        Self {
            work_buffer: Vec::new(),
            mean_squared_processor: FMeanSquaredIIR::new(
                params.sample_rate,
                params.num_channels,
                params.analysis_window_msec,
            ),
            true_peak_processor: FTruePeak::new(true_peak_channels),
            smoother: FAttackReleaseSmoother::new(
                params.sample_rate,
                params.num_channels,
                params.attack_time_msec,
                params.release_time_msec,
                params.is_analog,
            ),
            num_channels: params.num_channels,
            env_mode: params.mode,
        }
    }

    /// Reinitialize the follower with new parameters.
    pub fn init(&mut self, params: &FEnvelopeFollowerInitParams) {
        let true_peak_channels = if params.mode == EPeakMode::TruePeak {
            params.num_channels
        } else {
            0
        };
        self.smoother = FAttackReleaseSmoother::new(
            params.sample_rate,
            params.num_channels,
            params.attack_time_msec,
            params.release_time_msec,
            params.is_analog,
        );
        self.mean_squared_processor = FMeanSquaredIIR::new(
            params.sample_rate,
            params.num_channels,
            params.analysis_window_msec,
        );
        self.true_peak_processor = FTruePeak::new(true_peak_channels);
        self.num_channels = params.num_channels;
        self.env_mode = params.mode;
    }

    /// Return the number of interleaved channels.
    pub fn get_num_channels(&self) -> usize {
        self.num_channels
    }

    /// Return the configured sample rate.
    pub fn get_sample_rate(&self) -> f32 {
        self.smoother.get_sample_rate()
    }

    /// Return the attack time in milliseconds.
    pub fn get_attack_time_msec(&self) -> f32 {
        self.smoother.get_attack_time_msec()
    }

    /// Return the release time in milliseconds.
    pub fn get_release_time_msec(&self) -> f32 {
        self.smoother.get_release_time_msec()
    }

    /// Return whether analog time constants are enabled.
    pub fn get_analog(&self) -> bool {
        self.smoother.get_analog()
    }

    /// Return the detection mode.
    pub fn get_mode(&self) -> EPeakMode {
        self.env_mode
    }

    /// Change the number of interleaved channels.
    pub fn set_num_channels(&mut self, num_channels: usize) {
        if num_channels != self.num_channels {
            self.smoother.set_num_channels(num_channels);
            self.mean_squared_processor.set_num_channels(num_channels);
            self.true_peak_processor
                .set_num_channels(if self.env_mode == EPeakMode::TruePeak {
                    num_channels
                } else {
                    0
                });
            self.num_channels = num_channels;
        }
    }

    /// Change the analog/digital time constant mode.
    pub fn set_analog(&mut self, is_analog: bool) {
        self.smoother.set_analog(is_analog);
    }

    /// Change the attack time in milliseconds.
    pub fn set_attack_time(&mut self, attack_time_msec: f32) {
        self.smoother.set_attack_time(attack_time_msec);
    }

    /// Change the release time in milliseconds.
    pub fn set_release_time(&mut self, release_time_msec: f32) {
        self.smoother.set_release_time(release_time_msec);
    }

    /// Change the detection mode and update true-peak channel state.
    pub fn set_mode(&mut self, mode: EPeakMode) {
        self.env_mode = mode;
        self.true_peak_processor
            .set_num_channels(if mode == EPeakMode::TruePeak {
                self.num_channels
            } else {
                0
            });
    }

    /// Compute envelopes into an output buffer.
    pub fn process_audio(&mut self, in_buffer: &[f32], num_frames: usize, out_buffer: &mut [f32]) {
        let num_samples = num_frames * self.num_channels;
        if num_samples > 0 {
            self.process_work_buffer(in_buffer, num_frames);
            self.smoother
                .process_audio_out(&self.work_buffer, num_frames, out_buffer);
        }
    }

    /// Update only the final per-channel envelope values.
    pub fn process_audio_final(&mut self, in_buffer: &[f32], num_frames: usize) {
        let num_samples = num_frames * self.num_channels;
        if num_samples > 0 {
            self.process_work_buffer(in_buffer, num_frames);
            self.smoother.process_audio(&self.work_buffer, num_frames);
        }
    }

    /// Build the pre-smoothed work buffer for the selected detection mode.
    fn process_work_buffer(&mut self, in_buffer: &[f32], num_frames: usize) {
        let num_samples = num_frames * self.num_channels;
        if num_samples == 0 {
            return;
        }
        self.work_buffer.clear();
        self.work_buffer.resize(num_samples, 0.0);
        match self.env_mode {
            EPeakMode::RootMeanSquared => {
                self.mean_squared_processor.process_audio(
                    in_buffer,
                    num_frames,
                    &mut self.work_buffer,
                );
                float_array_math::array_sqrt_in_place(&mut self.work_buffer);
            }
            EPeakMode::MeanSquared => {
                self.mean_squared_processor.process_audio(
                    in_buffer,
                    num_frames,
                    &mut self.work_buffer,
                );
            }
            EPeakMode::Peak => {
                float_array_math::array_abs(&in_buffer[..num_samples], &mut self.work_buffer);
            }
            EPeakMode::TruePeak => {
                self.true_peak_processor.process_audio(
                    in_buffer,
                    num_frames,
                    &mut self.work_buffer,
                );
            }
            EPeakMode::Count => {}
        }
    }

    /// Return the latest smoothed envelope values.
    pub fn get_envelope_values(&self) -> &[f32] {
        self.smoother.get_envelope_values()
    }

    /// Reset all detector and smoother state.
    pub fn reset(&mut self) {
        self.mean_squared_processor.reset();
        self.true_peak_processor.reset();
        self.smoother.reset();
    }
}

/// Parameters for a decimating envelope follower.
#[derive(Clone)]
pub struct FDecimatedEnvelopeFollowerInitParams {
    pub envelope_follower_params: FEnvelopeFollowerInitParams,
    pub decimation_factor: i32,
}

impl Default for FDecimatedEnvelopeFollowerInitParams {
    /// Create a pass-through envelope follower configuration.
    fn default() -> Self {
        Self {
            envelope_follower_params: FEnvelopeFollowerInitParams::default(),
            decimation_factor: 0,
        }
    }
}

/// Decimates and folds multichannel input before envelope following.
pub struct FDecimatedEnvelopeFollower {
    envelope_follower: FEnvelopeFollower,
    decimated_buffer: Vec<f32>,
    settings: FEnvelopeFollowerInitParams,
    decimation_factor: i32,
}

impl Default for FDecimatedEnvelopeFollower {
    /// Create a pass-through decimated envelope follower.
    fn default() -> Self {
        let mut follower = Self {
            envelope_follower: FEnvelopeFollower::new(),
            decimated_buffer: Vec::new(),
            settings: FEnvelopeFollowerInitParams::default(),
            decimation_factor: 0,
        };
        follower.configure();
        follower
    }
}

impl FDecimatedEnvelopeFollower {
    /// Create a pass-through decimated envelope follower.
    pub fn new() -> Self {
        Self::default()
    }

    /// Create a decimated envelope follower from explicit parameters.
    pub fn with_params(params: &FDecimatedEnvelopeFollowerInitParams) -> Self {
        let mut follower = Self {
            envelope_follower: FEnvelopeFollower::new(),
            decimated_buffer: Vec::new(),
            settings: FEnvelopeFollowerInitParams::default(),
            decimation_factor: 0,
        };
        follower.init(params);
        follower
    }

    /// Initialize the follower and configure the underlying envelope follower.
    pub fn init(&mut self, params: &FDecimatedEnvelopeFollowerInitParams) {
        self.settings = params.envelope_follower_params.clone();
        self.decimation_factor = params.decimation_factor;
        self.configure();
    }

    /// Apply the decimation factor and channel count to the inner follower.
    fn configure(&mut self) {
        let mut params = self.settings.clone();
        if self.decimation_factor >= 1 {
            params.sample_rate = self.settings.sample_rate / self.decimation_factor as f32;
            params.num_channels = 1;
        }
        self.envelope_follower.init(&params);
    }

    /// Change the decimation factor and reconfigure the follower.
    pub fn set_decimation_factor(&mut self, decimation_factor: i32) {
        if decimation_factor != self.decimation_factor {
            self.decimation_factor = decimation_factor;
            self.configure();
        }
    }

    /// Change the number of channels in the full-rate input.
    pub fn set_num_input_channels(&mut self, num_channels: usize) {
        if num_channels != self.settings.num_channels {
            self.settings.num_channels = num_channels;
            self.configure();
        }
    }

    /// Change the analog/digital time constant mode.
    pub fn set_analog(&mut self, is_analog: bool) {
        self.settings.is_analog = is_analog;
        self.envelope_follower.set_analog(is_analog);
    }

    /// Change the attack time in milliseconds.
    pub fn set_attack_time_msec(&mut self, attack_time_msec: f32) {
        self.settings.attack_time_msec = attack_time_msec;
        self.envelope_follower.set_attack_time(attack_time_msec);
    }

    /// Change the release time in milliseconds.
    pub fn set_release_time_msec(&mut self, release_time_msec: f32) {
        self.settings.release_time_msec = release_time_msec;
        self.envelope_follower.set_release_time(release_time_msec);
    }

    /// Change the detection mode.
    pub fn set_mode(&mut self, mode: EPeakMode) {
        self.settings.mode = mode;
        self.envelope_follower.set_mode(mode);
    }

    /// Return the configured decimation factor.
    pub fn get_decimation_factor(&self) -> i32 {
        self.decimation_factor
    }

    /// Return the number of channels in the input signal.
    pub fn get_num_input_channels(&self) -> usize {
        self.settings.num_channels
    }

    /// Return the attack time in milliseconds.
    pub fn get_attack_time_msec(&self) -> f32 {
        self.envelope_follower.get_attack_time_msec()
    }

    /// Return the release time in milliseconds.
    pub fn get_release_time_msec(&self) -> f32 {
        self.envelope_follower.get_release_time_msec()
    }

    /// Process full-rate interleaved input through the decimating follower.
    pub fn process_audio(&mut self, in_buffer: &[f32], num_frames: usize) {
        if self.decimation_factor < 1 {
            self.envelope_follower
                .process_audio_final(in_buffer, num_frames);
            return;
        }
        let factor = self.decimation_factor as usize;
        let num_input_channels = self.settings.num_channels;
        let num_decimated_frames = num_frames / factor;
        let num_samples_per_group = factor * num_input_channels;
        self.decimated_buffer.clear();
        self.decimated_buffer.resize(num_decimated_frames, 0.0);
        if num_decimated_frames > 0 {
            for (out_frame, slot) in self
                .decimated_buffer
                .iter_mut()
                .enumerate()
                .take(num_decimated_frames)
            {
                let group_start = out_frame * num_samples_per_group;
                let mut max_abs = 0.0f32;
                for sample_index in 0..num_samples_per_group {
                    max_abs = max_abs.max(in_buffer[group_start + sample_index].abs());
                }
                *slot = max_abs;
            }
        }
        self.envelope_follower
            .process_audio_final(&self.decimated_buffer, num_decimated_frames);
    }

    /// Return the final envelope values.
    pub fn get_envelope_values(&self) -> &[f32] {
        self.envelope_follower.get_envelope_values()
    }

    /// Reset the inner envelope follower.
    pub fn reset(&mut self) {
        self.envelope_follower.reset();
    }

    /// Borrow the inner envelope follower.
    pub fn get_envelope_follower(&self) -> &FEnvelopeFollower {
        &self.envelope_follower
    }
}

/// Parameters for the inline envelope follower.
#[derive(Clone)]
pub struct FInlineEnvelopeFollowerInitParams {
    pub sample_rate: f32,
    pub attack_time_msec: f32,
    pub release_time_msec: f32,
    pub mode: EPeakMode,
    pub is_analog: bool,
    pub analysis_window_msec: f32,
}

impl Default for FInlineEnvelopeFollowerInitParams {
    /// Create the UE default inline follower parameters.
    fn default() -> Self {
        Self {
            sample_rate: 48000.0,
            attack_time_msec: 10.0,
            release_time_msec: 100.0,
            mode: EPeakMode::Peak,
            is_analog: true,
            analysis_window_msec: 5.0,
        }
    }
}

/// A sample-at-a-time envelope follower with inlineable attack and release math.
pub struct FInlineEnvelopeFollower {
    attack_release: FAttackRelease,
    value: f32,
    mode: EPeakMode,
    analysis_value: f32,
    analysis_window_msec: f32,
    analysis_filter_alpha: f32,
    analysis_filter_beta: f32,
}

impl Default for FInlineEnvelopeFollower {
    /// Create an inline envelope follower with default parameters.
    fn default() -> Self {
        Self::new(&FInlineEnvelopeFollowerInitParams::default())
    }
}

impl FInlineEnvelopeFollower {
    /// Create an inline envelope follower from parameters.
    pub fn new(params: &FInlineEnvelopeFollowerInitParams) -> Self {
        let mode = if params.mode != EPeakMode::TruePeak {
            params.mode
        } else {
            EPeakMode::Peak
        };
        let mut follower = Self {
            attack_release: FAttackRelease::new(
                params.sample_rate,
                params.attack_time_msec,
                params.release_time_msec,
                params.is_analog,
            ),
            value: 0.0,
            mode,
            analysis_value: 0.0,
            analysis_window_msec: 5.0,
            analysis_filter_alpha: 0.0,
            analysis_filter_beta: 1.0,
        };
        follower.set_analysis_window(params.analysis_window_msec);
        follower
    }

    /// Reinitialize the inline follower from parameters.
    pub fn init(&mut self, params: &FInlineEnvelopeFollowerInitParams) {
        self.attack_release.set_sample_rate(params.sample_rate);
        self.attack_release.set_attack_time(params.attack_time_msec);
        self.attack_release
            .set_release_time(params.release_time_msec);
        self.set_mode(if params.mode != EPeakMode::TruePeak {
            params.mode
        } else {
            EPeakMode::Peak
        });
        self.attack_release.set_analog(params.is_analog);
        self.set_analysis_window(params.analysis_window_msec);
    }

    /// Change the detection mode, ignoring true-peak mode.
    pub fn set_mode(&mut self, mode: EPeakMode) {
        if mode != EPeakMode::TruePeak {
            self.mode = mode;
        }
    }

    /// Set the analysis window length for mean-squared modes.
    pub fn set_analysis_window(&mut self, analysis_window_msec: f32) {
        if analysis_window_msec > 0.0 {
            self.analysis_window_msec = analysis_window_msec;
            self.init_mean_squared_coefficients(
                analysis_window_msec,
                self.attack_release.get_sample_rate(),
            );
        }
    }

    /// Forward the attack time change to the timing state.
    pub fn set_attack_time(&mut self, attack_time_msec: f32) {
        self.attack_release.set_attack_time(attack_time_msec);
    }

    /// Forward the release time change to the timing state.
    pub fn set_release_time(&mut self, release_time_msec: f32) {
        self.attack_release.set_release_time(release_time_msec);
    }

    /// Forward the analog/digital mode change to the timing state.
    pub fn set_analog(&mut self, is_analog: bool) {
        self.attack_release.set_analog(is_analog);
    }

    /// Return the configured sample rate.
    pub fn get_sample_rate(&self) -> f32 {
        self.attack_release.get_sample_rate()
    }

    /// Normalize one input sample for the selected detection mode.
    fn normalize_sample(&mut self, in_sample: f32) -> f32 {
        match self.mode {
            EPeakMode::Peak => in_sample.abs(),
            EPeakMode::MeanSquared => {
                let sample_squared = in_sample * in_sample;
                self.analysis_value = self.analysis_filter_beta * sample_squared
                    + self.analysis_filter_alpha * self.analysis_value;
                self.analysis_value
            }
            EPeakMode::RootMeanSquared => {
                let sample_squared = in_sample * in_sample;
                self.analysis_value = self.analysis_filter_beta * sample_squared
                    + self.analysis_filter_alpha * self.analysis_value;
                self.analysis_value.sqrt()
            }
            EPeakMode::TruePeak | EPeakMode::Count => in_sample,
        }
    }

    /// Process one sample and return the smoothed envelope value.
    pub fn process_sample(&mut self, in_sample: f32) -> f32 {
        let norm_sample = self.normalize_sample(in_sample);
        let diff = self.value - norm_sample;
        if self.value <= norm_sample {
            self.value = self.attack_release.get_attack_time_samples() * diff + norm_sample;
        } else {
            self.value = self.attack_release.get_release_time_samples() * diff + norm_sample;
        }
        self.value
    }

    /// Normalize interleaved samples for the selected detection mode.
    fn normalize_samples(
        &mut self,
        in_samples: &[f32],
        num_samples: usize,
        out_samples: &mut [f32],
    ) {
        match self.mode {
            EPeakMode::Peak => {
                float_array_math::array_abs(
                    &in_samples[..num_samples],
                    &mut out_samples[..num_samples],
                );
            }
            EPeakMode::MeanSquared => {
                float_array_math::array_square(
                    &in_samples[..num_samples],
                    &mut out_samples[..num_samples],
                );
                for value in &mut out_samples[..num_samples] {
                    self.analysis_value = self.analysis_filter_beta * *value
                        + self.analysis_filter_alpha * self.analysis_value;
                    *value = self.analysis_value;
                }
            }
            EPeakMode::RootMeanSquared => {
                float_array_math::array_square(
                    &in_samples[..num_samples],
                    &mut out_samples[..num_samples],
                );
                for value in &mut out_samples[..num_samples] {
                    self.analysis_value = self.analysis_filter_beta * *value
                        + self.analysis_filter_alpha * self.analysis_value;
                    *value = self.analysis_value;
                }
                float_array_math::array_sqrt_in_place(&mut out_samples[..num_samples]);
            }
            EPeakMode::TruePeak | EPeakMode::Count => {
                out_samples[..num_samples].copy_from_slice(&in_samples[..num_samples]);
            }
        }
    }

    /// Process a buffer of samples into smoothed envelope output.
    pub fn process_buffer(
        &mut self,
        in_samples: &[f32],
        num_samples: usize,
        out_samples: &mut [f32],
    ) {
        self.normalize_samples(in_samples, num_samples, out_samples);
        for value in &mut out_samples[..num_samples] {
            let norm_sample = *value;
            let diff = self.value - norm_sample;
            if self.value <= norm_sample {
                self.value = self.attack_release.get_attack_time_samples() * diff + norm_sample;
            } else {
                self.value = self.attack_release.get_release_time_samples() * diff + norm_sample;
            }
            *value = self.value;
        }
    }

    /// Reset the current envelope value.
    pub fn reset(&mut self) {
        self.value = 0.0;
    }

    /// Return the most recent envelope value.
    pub fn get_value(&self) -> f32 {
        self.value
    }

    /// Recompute the mean-squared analysis filter coefficients.
    fn init_mean_squared_coefficients(&mut self, win_msec: f32, sample_rate: f32) {
        if sample_rate > 0.0 && win_msec > 0.0 {
            self.analysis_filter_alpha = (-1000.0 / (sample_rate * win_msec)).exp();
            self.analysis_filter_beta = 1.0 - self.analysis_filter_alpha;
        }
    }
}
