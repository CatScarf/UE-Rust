use crate::dsp;
use crate::envelope_follower;
use crate::filter::{EBiquadFilter, FBiquadFilter};
use crate::float_array_math;
use crate::integer_delay::FIntegerDelay;

/// Dynamic range processing modes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EDynamicsProcessingMode {
    Compressor,
    Limiter,
    Expander,
    Gate,
    UpwardsCompressor,
}

/// Channel linking mode for gain computation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EDynamicsProcessorChannelLinkMode {
    Disabled,
    Average,
    Peak,
}

#[derive(Clone, Copy, Default)]
struct FKneePoint {
    x: f32,
    y: f32,
}

/// A multi-channel compressor, limiter, expander or gate with optional sidechain.
pub struct FDynamicsProcessor {
    input_lowshelf_filter: FBiquadFilter,
    input_highshelf_filter: FBiquadFilter,
    processing_mode: EDynamicsProcessingMode,
    slope_factor: f32,
    envelope_follower_peak_mode: envelope_follower::EPeakMode,
    lookahead_delay: Vec<FIntegerDelay>,
    env_follower: Vec<envelope_follower::FInlineEnvelopeFollower>,
    detector_outs: Vec<f32>,
    gain: Vec<f32>,
    lookahead_delay_msec: f32,
    attack_time_msec: f32,
    release_time_msec: f32,
    threshold_db: f32,
    ratio: f32,
    half_knee_bandwidth_db: f32,
    input_gain: f32,
    output_gain: f32,
    key_gain: f32,
    sample_rate: f32,
    link_mode: EDynamicsProcessorChannelLinkMode,
    is_analog_mode: bool,
    key_audition_enabled: bool,
    key_highshelf_enabled: bool,
    key_lowshelf_enabled: bool,
    knee_points: [FKneePoint; 2],
    denominator0_minus1: f32,
    denominator1_minus0: f32,
}

const UPWARDS_COMPRESSION_MAX_GAIN: f32 = 36.0;
const MAX_LOOKAHEAD_MSEC: f32 = 100.0;

impl Default for FDynamicsProcessor {
    /// Create a dynamics processor with the UE default compressor settings.
    fn default() -> Self {
        let mut processor = Self {
            input_lowshelf_filter: FBiquadFilter::new(),
            input_highshelf_filter: FBiquadFilter::new(),
            processing_mode: EDynamicsProcessingMode::Compressor,
            slope_factor: 0.0,
            envelope_follower_peak_mode: envelope_follower::EPeakMode::Peak,
            lookahead_delay: Vec::new(),
            env_follower: Vec::new(),
            detector_outs: Vec::new(),
            gain: Vec::new(),
            lookahead_delay_msec: 10.0,
            attack_time_msec: 20.0,
            release_time_msec: 1000.0,
            threshold_db: -6.0,
            ratio: 1.0,
            half_knee_bandwidth_db: 5.0,
            input_gain: 1.0,
            output_gain: 1.0,
            key_gain: 1.0,
            sample_rate: 48000.0,
            link_mode: EDynamicsProcessorChannelLinkMode::Disabled,
            is_analog_mode: true,
            key_audition_enabled: false,
            key_highshelf_enabled: false,
            key_lowshelf_enabled: false,
            knee_points: [FKneePoint::default(); 2],
            denominator0_minus1: 0.0,
            denominator1_minus0: 0.0,
        };
        processor.calculate_slope();
        processor
    }
}

impl FDynamicsProcessor {
    /// Create a dynamics processor with the UE default compressor settings.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initialize the processor for a sample rate and channel count.
    pub fn init(&mut self, sample_rate: f32, num_channels: usize) {
        assert!(
            sample_rate > 0.0,
            "Dynamics processor sample rate must be positive"
        );
        self.sample_rate = sample_rate;
        self.set_num_channels(num_channels);
        self.set_key_num_channels(num_channels);
        let params = self.inline_params();
        for env_follower in self.env_follower.iter_mut().take(num_channels) {
            env_follower.init(&params);
        }
        self.input_lowshelf_filter.init(
            sample_rate,
            num_channels,
            EBiquadFilter::LowShelf,
            20000.0,
            2.0,
            0.0,
        );
        self.input_highshelf_filter.init(
            sample_rate,
            num_channels,
            EBiquadFilter::HighShelf,
            20000.0,
            2.0,
            0.0,
        );
        self.detector_outs = vec![0.0; num_channels];
        self.gain = vec![0.0; num_channels];
    }

    /// Build the current inline envelope follower parameters.
    fn inline_params(&self) -> envelope_follower::FInlineEnvelopeFollowerInitParams {
        envelope_follower::FInlineEnvelopeFollowerInitParams {
            sample_rate: self.sample_rate,
            attack_time_msec: self.attack_time_msec,
            release_time_msec: self.release_time_msec,
            mode: self.envelope_follower_peak_mode,
            is_analog: self.is_analog_mode,
            analysis_window_msec: 5.0,
        }
    }

    /// Return the number of audio channels.
    pub fn get_num_channels(&self) -> usize {
        self.gain.len()
    }

    /// Return the number of key channels.
    pub fn get_key_num_channels(&self) -> usize {
        self.env_follower.len()
    }

    /// Return the maximum supported lookahead in milliseconds.
    pub fn get_max_lookahead_msec(&self) -> f32 {
        MAX_LOOKAHEAD_MSEC
    }

    /// Set the lookahead delay in milliseconds, capped at the maximum.
    pub fn set_lookahead_msec(&mut self, lookahead_msec: f32) {
        self.lookahead_delay_msec = lookahead_msec.min(MAX_LOOKAHEAD_MSEC);
        let num_delay_frames = self.get_num_delay_frames();
        for delay in &mut self.lookahead_delay {
            delay.set_delay_length_samples(num_delay_frames);
        }
    }

    /// Set the attack time in milliseconds.
    pub fn set_attack_time(&mut self, attack_time_msec: f32) {
        self.attack_time_msec = attack_time_msec;
        for follower in &mut self.env_follower {
            follower.set_attack_time(attack_time_msec);
        }
    }

    /// Set the release time in milliseconds.
    pub fn set_release_time(&mut self, release_time_msec: f32) {
        self.release_time_msec = release_time_msec;
        for follower in &mut self.env_follower {
            follower.set_release_time(release_time_msec);
        }
    }

    /// Set the threshold in decibels and rebuild the knee points.
    pub fn set_threshold(&mut self, threshold_db: f32) {
        self.threshold_db = threshold_db;
        self.calculate_knee();
    }

    /// Set the compression ratio and rebuild the slope.
    pub fn set_ratio(&mut self, compression_ratio: f32) {
        self.ratio = compression_ratio.max(dsp::SMALL_NUMBER);
        self.calculate_slope();
    }

    /// Set the full knee bandwidth in decibels.
    pub fn set_knee_bandwidth(&mut self, knee_bandwidth_db: f32) {
        self.half_knee_bandwidth_db = 0.5 * knee_bandwidth_db;
        self.calculate_knee();
    }

    /// Set the input gain in decibels.
    pub fn set_input_gain(&mut self, input_gain_db: f32) {
        self.input_gain = dsp::convert_to_linear(input_gain_db);
    }

    /// Enable or disable key audition output.
    pub fn set_key_audition(&mut self, audition_enabled: bool) {
        self.key_audition_enabled = audition_enabled;
    }

    /// Set the key gain in decibels.
    pub fn set_key_gain(&mut self, key_gain_db: f32) {
        self.key_gain = dsp::convert_to_linear(key_gain_db);
    }

    /// Set the key high-shelf cutoff frequency.
    pub fn set_key_highshelf_cutoff_frequency(&mut self, cutoff_frequency: f32) {
        self.input_highshelf_filter.set_frequency(cutoff_frequency);
    }

    /// Enable or disable the key high-shelf filter.
    pub fn set_key_highshelf_enabled(&mut self, enabled: bool) {
        self.key_highshelf_enabled = enabled;
    }

    /// Set the key high-shelf gain in decibels.
    pub fn set_key_highshelf_gain(&mut self, gain_db: f32) {
        self.input_highshelf_filter.set_gain_db(gain_db);
    }

    /// Set the key low-shelf cutoff frequency.
    pub fn set_key_lowshelf_cutoff_frequency(&mut self, cutoff_frequency: f32) {
        self.input_lowshelf_filter.set_frequency(cutoff_frequency);
    }

    /// Enable or disable the key low-shelf filter.
    pub fn set_key_lowshelf_enabled(&mut self, enabled: bool) {
        self.key_lowshelf_enabled = enabled;
    }

    /// Set the key low-shelf gain in decibels.
    pub fn set_key_lowshelf_gain(&mut self, gain_db: f32) {
        self.input_lowshelf_filter.set_gain_db(gain_db);
    }

    /// Change the number of key channels and resize key state.
    pub fn set_key_num_channels(&mut self, num_channels: usize) {
        if num_channels != self.env_follower.len() {
            self.env_follower.clear();
            let params = self.inline_params();
            for _ in 0..num_channels {
                self.env_follower
                    .push(envelope_follower::FInlineEnvelopeFollower::new(&params));
            }
        }
        if num_channels != self.input_lowshelf_filter.get_num_channels() {
            self.input_lowshelf_filter.init(
                self.sample_rate,
                num_channels,
                EBiquadFilter::LowShelf,
                20000.0,
                2.0,
                0.0,
            );
        }
        if num_channels != self.input_highshelf_filter.get_num_channels() {
            self.input_highshelf_filter.init(
                self.sample_rate,
                num_channels,
                EBiquadFilter::HighShelf,
                20000.0,
                2.0,
                0.0,
            );
        }
        if num_channels != self.detector_outs.len() {
            self.detector_outs = vec![0.0; num_channels];
        }
    }

    /// Set the output gain in decibels.
    pub fn set_output_gain(&mut self, output_gain_db: f32) {
        self.output_gain = dsp::convert_to_linear(output_gain_db);
    }

    /// Set the channel link mode used for gain computation.
    pub fn set_channel_link_mode(&mut self, link_mode: EDynamicsProcessorChannelLinkMode) {
        self.link_mode = link_mode;
    }

    /// Select analog or digital envelope timing behavior.
    pub fn set_analog_mode(&mut self, is_analog_mode: bool) {
        self.is_analog_mode = is_analog_mode;
        for follower in &mut self.env_follower {
            follower.set_analog(is_analog_mode);
        }
    }

    /// Change the audio channel count and resize lookahead state.
    pub fn set_num_channels(&mut self, num_channels: usize) {
        if num_channels != self.gain.len() {
            self.gain = vec![0.0; num_channels];
        }
        if num_channels != self.lookahead_delay.len() {
            let max_num_delay_frames =
                (MAX_LOOKAHEAD_MSEC * self.sample_rate / 1000.0).ceil() as i32;
            let max_num_delay_frames = max_num_delay_frames.max(1) as usize;
            let num_delay_frames = self.get_num_delay_frames();
            self.lookahead_delay.clear();
            for _ in 0..num_channels {
                self.lookahead_delay.push(FIntegerDelay::new(
                    max_num_delay_frames,
                    num_delay_frames,
                    32,
                ));
            }
        }
    }

    /// Set the envelope follower detection mode.
    pub fn set_peak_mode(&mut self, peak_mode: envelope_follower::EPeakMode) {
        self.envelope_follower_peak_mode = peak_mode;
        for follower in &mut self.env_follower {
            follower.set_mode(peak_mode);
        }
    }

    /// Change the processing mode and rebuild the slope.
    pub fn set_processing_mode(&mut self, processing_mode: EDynamicsProcessingMode) {
        self.processing_mode = processing_mode;
        self.calculate_slope();
    }

    /// Process one interleaved frame with a separate key frame.
    pub fn process_audio_frame(
        &mut self,
        in_frame: &[f32],
        out_frame: &mut [f32],
        in_key_frame: &[f32],
    ) {
        let key_is_input = std::ptr::eq(in_frame.as_ptr(), in_key_frame.as_ptr());
        if self.process_key_frame(in_key_frame, out_frame, key_is_input) {
            let num_channels = self.get_num_channels();
            for channel in 0..num_channels {
                let lookahead_output =
                    self.lookahead_delay[channel].process_audio_sample(in_frame[channel]);
                out_frame[channel] =
                    self.gain[channel] * lookahead_output * self.output_gain * self.input_gain;
            }
        }
    }

    /// Process one interleaved frame and also return the applied gain.
    pub fn process_audio_frame_with_gain(
        &mut self,
        in_frame: &[f32],
        out_frame: &mut [f32],
        in_key_frame: &[f32],
        out_gain: &mut [f32],
    ) {
        let key_is_input = std::ptr::eq(in_frame.as_ptr(), in_key_frame.as_ptr());
        if self.process_key_frame(in_key_frame, out_frame, key_is_input) {
            let num_channels = self.get_num_channels();
            for channel in 0..num_channels {
                let lookahead_output =
                    self.lookahead_delay[channel].process_audio_sample(in_frame[channel]);
                out_frame[channel] =
                    self.gain[channel] * lookahead_output * self.output_gain * self.input_gain;
                out_gain[channel] = self.gain[channel];
            }
        }
    }

    /// Process an interleaved audio buffer with an optional key buffer.
    pub fn process_audio(
        &mut self,
        in_buffer: &[f32],
        out_buffer: &mut [f32],
        in_key_buffer: Option<&[f32]>,
        out_envelope: Option<&mut [f32]>,
    ) {
        let num_channels = self.get_num_channels();
        if num_channels == 0 {
            return;
        }
        let num_frames = in_buffer.len() / num_channels;
        let key_num_channels = self.get_key_num_channels();
        let mut input_channels = vec![vec![0.0; num_frames]; num_channels];
        for frame in 0..num_frames {
            for channel in 0..num_channels {
                input_channels[channel][frame] = in_buffer[frame * num_channels + channel];
            }
        }
        let key_channels = in_key_buffer.map(|key_buffer| {
            let mut channels = vec![vec![0.0; num_frames]; key_num_channels];
            for frame in 0..num_frames {
                for channel in 0..key_num_channels {
                    channels[channel][frame] = key_buffer[frame * key_num_channels + channel];
                }
            }
            channels
        });
        if key_num_channels > num_channels {
            self.set_key_num_channels(num_channels);
        }
        let mut output_channels = vec![vec![0.0; num_frames]; num_channels];
        let envelope_count = num_channels.max(self.get_key_num_channels());
        let mut envelope_channels = vec![vec![0.0; num_frames]; envelope_count];
        let input_refs: Vec<&[f32]> = input_channels.iter().map(Vec::as_slice).collect();
        let mut output_refs: Vec<&mut [f32]> =
            output_channels.iter_mut().map(Vec::as_mut_slice).collect();
        let key_refs: Option<Vec<&[f32]>> = key_channels
            .as_ref()
            .map(|channels| channels.iter().map(Vec::as_slice).collect());
        let mut envelope_refs: Vec<&mut [f32]> = envelope_channels
            .iter_mut()
            .map(Vec::as_mut_slice)
            .collect();
        self.process_deinterleave_internal(
            &input_refs,
            num_frames,
            &mut output_refs,
            key_refs.as_deref(),
            &mut envelope_refs,
        );
        for frame in 0..num_frames {
            for channel in 0..num_channels {
                out_buffer[frame * num_channels + channel] = output_channels[channel][frame];
            }
        }
        if let Some(out_envelope) = out_envelope {
            for frame in 0..num_frames {
                for channel in 0..num_channels {
                    out_envelope[frame * num_channels + channel] =
                        envelope_channels[channel][frame];
                }
            }
        }
    }

    /// Process non-interleaved multichannel buffers with optional key buffers.
    pub fn process_audio_planar(
        &mut self,
        in_buffers: &[&[f32]],
        num_frames: usize,
        out_buffers: &mut [&mut [f32]],
        in_key_buffers: Option<&[&[f32]]>,
        out_envelopes: &mut [&mut [f32]],
    ) {
        let num_channels = self.get_num_channels();
        if self.get_key_num_channels() > num_channels {
            self.set_key_num_channels(num_channels);
        }
        self.process_deinterleave_internal(
            in_buffers,
            num_frames,
            out_buffers,
            in_key_buffers,
            out_envelopes,
        );
    }

    /// Process one channel-block of deinterleaved audio and sidechain data.
    fn process_deinterleave_internal(
        &mut self,
        in_buffers: &[&[f32]],
        num_frames: usize,
        out_buffers: &mut [&mut [f32]],
        in_key_buffers: Option<&[&[f32]]>,
        out_envelopes: &mut [&mut [f32]],
    ) {
        let key_num_channels = self.get_key_num_channels();
        let num_channels = self.get_num_channels();
        let key_is_input = in_key_buffers.is_none();
        let mut key_sources: Vec<Vec<f32>> = if let Some(key_buffers) = in_key_buffers {
            (0..key_num_channels)
                .map(|channel| key_buffers[channel][..num_frames].to_vec())
                .collect()
        } else {
            (0..key_num_channels)
                .map(|channel| in_buffers[channel][..num_frames].to_vec())
                .collect()
        };
        if self.key_lowshelf_enabled && key_num_channels > 0 {
            let mut filtered = vec![vec![0.0; num_frames]; key_num_channels];
            let source_refs: Vec<&[f32]> = key_sources.iter().map(Vec::as_slice).collect();
            let mut filtered_refs: Vec<&mut [f32]> =
                filtered.iter_mut().map(Vec::as_mut_slice).collect();
            self.input_lowshelf_filter.process_audio_planar(
                &source_refs,
                num_frames,
                &mut filtered_refs,
            );
            key_sources = filtered;
        }
        if self.key_highshelf_enabled && key_num_channels > 0 {
            let mut filtered = vec![vec![0.0; num_frames]; key_num_channels];
            let source_refs: Vec<&[f32]> = key_sources.iter().map(Vec::as_slice).collect();
            let mut filtered_refs: Vec<&mut [f32]> =
                filtered.iter_mut().map(Vec::as_mut_slice).collect();
            self.input_highshelf_filter.process_audio_planar(
                &source_refs,
                num_frames,
                &mut filtered_refs,
            );
            key_sources = filtered;
        }
        let mut detector_gain = self.input_gain;
        if !key_is_input {
            detector_gain *= self.key_gain;
        }
        if self.key_audition_enabled {
            for channel in 0..num_channels {
                if channel < key_num_channels {
                    out_buffers[channel][..num_frames]
                        .copy_from_slice(&key_sources[channel][..num_frames]);
                } else {
                    out_buffers[channel][..num_frames].fill(0.0);
                }
            }
            return;
        }
        for channel in 0..key_num_channels {
            let scaled: Vec<f32> = key_sources[channel][..num_frames]
                .iter()
                .map(|value| value * detector_gain)
                .collect();
            self.env_follower[channel].process_buffer(&scaled, num_frames, out_envelopes[channel]);
        }
        let num_gain_channels: usize = match self.link_mode {
            EDynamicsProcessorChannelLinkMode::Average => {
                let mut linked = out_envelopes[0][..num_frames].to_vec();
                for envelope in out_envelopes
                    .iter()
                    .skip(1)
                    .take(key_num_channels.saturating_sub(1))
                {
                    for (value, other) in linked.iter_mut().zip(envelope[..num_frames].iter()) {
                        *value += *other;
                    }
                }
                let average = 1.0 / key_num_channels as f32;
                for value in &mut linked {
                    *value *= average;
                }
                float_array_math::array_magnitude_to_decibel_in_place(&mut linked, -96.0);
                self.compute_gains(&mut linked, num_frames);
                out_envelopes[0][..num_frames].copy_from_slice(&linked);
                1
            }
            EDynamicsProcessorChannelLinkMode::Peak => {
                let mut linked = out_envelopes[0][..num_frames].to_vec();
                for envelope in out_envelopes
                    .iter()
                    .skip(1)
                    .take(key_num_channels.saturating_sub(1))
                {
                    for (value, other) in linked.iter_mut().zip(envelope[..num_frames].iter()) {
                        *value = value.max(*other);
                    }
                }
                float_array_math::array_magnitude_to_decibel_in_place(&mut linked, -96.0);
                self.compute_gains(&mut linked, num_frames);
                out_envelopes[0][..num_frames].copy_from_slice(&linked);
                1
            }
            EDynamicsProcessorChannelLinkMode::Disabled => {
                for envelope_ref in out_envelopes.iter_mut().take(key_num_channels) {
                    let envelope = &mut **envelope_ref;
                    float_array_math::array_magnitude_to_decibel_in_place(
                        &mut envelope[..num_frames],
                        -96.0,
                    );
                    self.compute_gains(envelope, num_frames);
                }
                key_num_channels
            }
        };
        if num_gain_channels == 0 {
            return;
        }
        let out_and_in_gain = self.output_gain * self.input_gain;
        for channel in 0..num_channels {
            let gain_channel = channel % num_gain_channels;
            let out_buffer = &mut *out_buffers[channel];
            self.lookahead_delay[channel].process_audio(
                &in_buffers[channel][..num_frames],
                &mut out_buffer[..num_frames],
            );
            let envelope = &out_envelopes[gain_channel];
            for index in 0..num_frames {
                out_buffer[index] *= envelope[index];
                out_buffer[index] *= out_and_in_gain;
            }
        }
    }

    /// Process one key frame and update detector and gain state.
    fn process_key_frame(
        &mut self,
        in_key_frame: &[f32],
        out_frame: &mut [f32],
        key_is_input: bool,
    ) -> bool {
        let key_num_channels = self.get_key_num_channels();
        let num_channels = self.get_num_channels();
        let mut key_values: Vec<f32> = if key_num_channels > 0 {
            in_key_frame[..key_num_channels].to_vec()
        } else {
            Vec::new()
        };
        if key_num_channels > 0 && self.key_lowshelf_enabled {
            let mut filtered = vec![0.0; key_num_channels];
            self.input_lowshelf_filter
                .process_audio_frame(&key_values, &mut filtered);
            key_values = filtered;
        }
        if key_num_channels > 0 && self.key_highshelf_enabled {
            let mut filtered = vec![0.0; key_num_channels];
            self.input_highshelf_filter
                .process_audio_frame(&key_values, &mut filtered);
            key_values = filtered;
        }
        let mut detector_gain = self.input_gain;
        if !key_is_input {
            detector_gain *= self.key_gain;
        }
        if self.key_audition_enabled {
            for (channel, sample) in out_frame.iter_mut().enumerate().take(num_channels) {
                let key_index = if key_num_channels > 0 {
                    channel % key_num_channels
                } else {
                    0
                };
                let key_value = key_values.get(key_index).copied().unwrap_or(0.0);
                *sample = detector_gain * key_value;
            }
            return false;
        }
        for (channel, key_value) in key_values.iter().enumerate() {
            let envelope = self.env_follower[channel].process_sample(detector_gain * *key_value);
            self.detector_outs[channel] = envelope;
        }
        match self.link_mode {
            EDynamicsProcessorChannelLinkMode::Average => {
                let mut key_out_linked = 0.0;
                for detector_out in self.detector_outs.iter().take(key_num_channels) {
                    key_out_linked += *detector_out;
                }
                key_out_linked /= key_num_channels as f32;
                let detector_out_linked_db = dsp::convert_to_decibels(key_out_linked);
                let computed_gain = self.compute_gain(detector_out_linked_db);
                for gain in self.gain.iter_mut().take(num_channels) {
                    *gain = computed_gain;
                }
            }
            EDynamicsProcessorChannelLinkMode::Peak => {
                let key_out_linked = self.detector_outs[..key_num_channels]
                    .iter()
                    .copied()
                    .fold(f32::NEG_INFINITY, f32::max);
                let key_out_linked_db = dsp::convert_to_decibels(if key_out_linked.is_finite() {
                    key_out_linked
                } else {
                    0.0
                });
                let computed_gain = self.compute_gain(key_out_linked_db);
                for gain in self.gain.iter_mut().take(num_channels) {
                    *gain = computed_gain;
                }
            }
            EDynamicsProcessorChannelLinkMode::Disabled => {
                for channel in 0..num_channels {
                    let key_index = channel % key_num_channels;
                    let channel_gain = self.detector_outs[key_index];
                    let key_out_db = dsp::convert_to_decibels(channel_gain);
                    let computed_gain = self.compute_gain(key_out_db);
                    self.gain[key_index] = computed_gain;
                }
            }
        }
        true
    }

    /// Test whether a detector level lies within the knee region.
    fn is_in_processing_threshold(&self, env_follower_db: f32) -> bool {
        if self.processing_mode == EDynamicsProcessingMode::UpwardsCompressor {
            return self.half_knee_bandwidth_db >= 0.0
                && env_follower_db < (self.threshold_db - self.half_knee_bandwidth_db)
                && env_follower_db > (self.threshold_db + self.half_knee_bandwidth_db);
        }
        self.half_knee_bandwidth_db >= 0.0
            && env_follower_db > (self.threshold_db - self.half_knee_bandwidth_db)
            && env_follower_db < (self.threshold_db + self.half_knee_bandwidth_db)
    }

    /// Compute the linear gain for one detector level in decibels.
    fn compute_gain(&self, env_follower_db: f32) -> f32 {
        let mut slope_this_sample = self.slope_factor;
        if self.is_in_processing_threshold(env_follower_db) {
            let mut lagrangian =
                (env_follower_db - self.knee_points[1].x) / self.denominator0_minus1;
            slope_this_sample = lagrangian * self.knee_points[0].y;
            lagrangian = (env_follower_db - self.knee_points[0].x) / self.denominator1_minus0;
            slope_this_sample += lagrangian * self.knee_points[1].y;
        }
        let mut output_gain_db = slope_this_sample * (self.threshold_db - env_follower_db);
        if self.processing_mode == EDynamicsProcessingMode::UpwardsCompressor {
            output_gain_db = dsp::clamp(output_gain_db, 0.0, UPWARDS_COMPRESSION_MAX_GAIN);
        } else {
            output_gain_db = output_gain_db.min(0.0);
        }
        dsp::convert_to_linear(output_gain_db)
    }

    /// Convert envelope decibel values into linear gains in place.
    fn compute_gains(&self, env_follower_db_out_gain: &mut [f32], num_samples: usize) {
        for value in &mut env_follower_db_out_gain[..num_samples] {
            let env_follower_db = *value;
            let mut slope_this_sample = self.slope_factor;
            if self.is_in_processing_threshold(env_follower_db) {
                let mut lagrangian =
                    (env_follower_db - self.knee_points[1].x) / self.denominator0_minus1;
                slope_this_sample = lagrangian * self.knee_points[0].y;
                lagrangian = (env_follower_db - self.knee_points[0].x) / self.denominator1_minus0;
                slope_this_sample += lagrangian * self.knee_points[1].y;
            }
            let mut output_gain_db = slope_this_sample * (self.threshold_db - env_follower_db);
            if self.processing_mode == EDynamicsProcessingMode::UpwardsCompressor {
                output_gain_db = dsp::clamp(output_gain_db, 0.0, UPWARDS_COMPRESSION_MAX_GAIN);
                *value = dsp::convert_to_linear(output_gain_db);
            } else {
                *value = if output_gain_db > -dsp::SMALL_NUMBER {
                    1.0
                } else {
                    dsp::convert_to_linear(output_gain_db)
                };
            }
        }
    }

    /// Compute the lookahead delay in whole sample frames.
    fn get_num_delay_frames(&self) -> usize {
        let frames = (self.lookahead_delay_msec * self.sample_rate / 1000.0).ceil() as i32;
        frames.max(0) as usize
    }

    /// Recompute the slope factor and knee for the active processing mode.
    fn calculate_slope(&mut self) {
        self.slope_factor = 0.0;
        match self.processing_mode {
            EDynamicsProcessingMode::UpwardsCompressor | EDynamicsProcessingMode::Compressor => {
                self.slope_factor = 1.0 - 1.0 / self.ratio;
            }
            EDynamicsProcessingMode::Limiter => {
                self.slope_factor = 1.0;
            }
            EDynamicsProcessingMode::Expander => {
                self.slope_factor = 1.0 / self.ratio - 1.0;
            }
            EDynamicsProcessingMode::Gate => {
                self.slope_factor = -1.0;
            }
        }
        self.calculate_knee();
    }

    /// Recompute the knee point coordinates and interpolation denominators.
    fn calculate_knee(&mut self) {
        self.knee_points[0].x = self.threshold_db - self.half_knee_bandwidth_db;
        self.knee_points[1].x = (self.threshold_db + self.half_knee_bandwidth_db).min(0.0);
        self.knee_points[0].y = 0.0;
        self.knee_points[1].y = self.slope_factor;
        self.denominator0_minus1 = self.knee_points[0].x - self.knee_points[1].x;
        if self.denominator0_minus1.abs() < dsp::SMALL_NUMBER {
            self.denominator0_minus1 = dsp::SMALL_NUMBER;
        }
        self.denominator1_minus0 = self.knee_points[1].x - self.knee_points[0].x;
        if self.denominator1_minus0.abs() < dsp::SMALL_NUMBER {
            self.denominator1_minus0 = dsp::SMALL_NUMBER;
        }
    }
}
