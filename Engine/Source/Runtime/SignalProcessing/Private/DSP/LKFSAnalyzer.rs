use crate::audio_fft::{EWindowType, ceil_log2};
use crate::fft_algorithm::{FFFTFactory, IFFTAlgorithm};
use crate::lkfs_utils::tune_sliding_window_hop_size;
use crate::loudness_analyzer::{
    ELoudnessAnalyzerScalingMethod, ELoudnessCurveType, FLoudnessAnalyzer,
    FLoudnessAnalyzerSettings, FMultichannelLoudnessAnalyzer,
};
use crate::sliding_window::{TSlidingBuffer, TSlidingWindow};
use std::collections::BTreeMap;

const INVALID_LOUDNESS: f32 = f32::MIN;
const ABSOLUTE_THRESHOLD_ENERGY: f32 = 1.17246636e-7;
const RELATIVE_THRESHOLD_ENERGY: f32 = 0.01;

/// Settings for the LKFS analyzer.
#[derive(Clone, Debug, PartialEq)]
pub struct FLKFSAnalyzerSettings {
    pub loudness_analyzer_settings: FLoudnessAnalyzerSettings,
    pub analysis_period: f32,
    pub analysis_window_duration: f32,
    pub short_term_loudness_duration: f32,
    pub integrated_loudness_analysis_period: f32,
    pub integrated_loudness_duration: f32,
    pub b_calculate_per_channel_loudness_range: bool,
    pub b_calculate_overall_loudness_range: bool,
}

impl Default for FLKFSAnalyzerSettings {
    /// Create the engine default LKFS analyzer settings.
    fn default() -> Self {
        Self {
            loudness_analyzer_settings: FLoudnessAnalyzerSettings {
                fft_size: 4096,
                window_type: EWindowType::None,
                loudness_curve_type: ELoudnessCurveType::K,
                min_analysis_frequency: 20.0,
                max_analysis_frequency: 24000.0,
                window_size: -1,
                scaling_method: ELoudnessAnalyzerScalingMethod::Corrected,
            },
            analysis_period: 0.1,
            analysis_window_duration: 0.4,
            short_term_loudness_duration: 3.0,
            integrated_loudness_analysis_period: 1.0,
            integrated_loudness_duration: 60.0,
            b_calculate_per_channel_loudness_range: false,
            b_calculate_overall_loudness_range: false,
        }
    }
}

/// One LKFS measurement for a channel or the overall mix.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FLKFSResult {
    pub channel: i32,
    pub timestamp: f32,
    pub energy: f32,
    pub loudness: f32,
    pub short_term_loudness: f32,
    pub integrated_loudness: f32,
    pub gated_loudness: f32,
    pub loudness_range: Option<(f32, f32)>,
}

/// Per-channel and overall LKFS results.
#[derive(Clone, Debug, Default)]
pub struct FLKFSAnalyzerResults {
    channel_results: BTreeMap<i32, Vec<FLKFSResult>>,
}

impl FLKFSAnalyzerResults {
    /// Return the number of individual channels in the results.
    pub fn get_num_channels(&self) -> i32 {
        let count = self.channel_results.len() as i32;
        if count > 0 { count - 1 } else { 0 }
    }

    /// Empty every channel's result lists while retaining allocations.
    pub fn reset(&mut self) {
        for results in self.channel_results.values_mut() {
            results.clear();
        }
    }

    /// Append one measurement.
    pub fn add(&mut self, in_results: FLKFSResult) {
        self.channel_results
            .entry(in_results.channel)
            .or_default()
            .push(in_results);
    }

    /// Return the measurements for one channel.
    pub fn get_channel_loudness_results(&self, channel_idx: i32) -> &[FLKFSResult] {
        self.channel_results
            .get(&channel_idx)
            .map(|results| results.as_slice())
            .unwrap_or(&[])
    }

    /// Return the overall loudness measurements.
    pub fn get_loudness_results(&self) -> &[FLKFSResult] {
        self.get_channel_loudness_results(FLKFSAnalyzer::CHANNEL_INDEX_OVERALL)
    }
}

/// Per-channel aggregate loudness statistics.
#[derive(Clone, Debug)]
struct FAggregateLoudnessStats {
    short_term_loudness: f32,
    integrated_loudness: f32,
    gated_loudness: f32,
    loudness_range: Option<(f32, f32)>,
}

impl Default for FAggregateLoudnessStats {
    /// Create stats with invalid loudness sentinels.
    fn default() -> Self {
        Self {
            short_term_loudness: INVALID_LOUDNESS,
            integrated_loudness: INVALID_LOUDNESS,
            gated_loudness: INVALID_LOUDNESS,
            loudness_range: None,
        }
    }
}

#[derive(Clone, Debug)]
struct FLoudnessRange {
    short_term_energy_history: Vec<f32>,
    max_short_term_history_size: u32,
    short_term_history_size: u32,
    short_term_write_index: u32,
}

impl FLoudnessRange {
    /// Create a loudness-range history for the requested capacity.
    fn new(in_max_short_term_history_size: u32) -> Self {
        Self {
            short_term_energy_history: vec![0.0; in_max_short_term_history_size as usize],
            max_short_term_history_size: in_max_short_term_history_size,
            short_term_history_size: 0,
            short_term_write_index: 0,
        }
    }

    /// Clear the range history.
    fn reset(&mut self) {
        self.short_term_history_size = 0;
        self.short_term_write_index = 0;
    }

    /// Add one short-term energy measurement to the ring history.
    fn add_short_term_energy_measurement(&mut self, in_short_term_energy: f32) {
        if self.max_short_term_history_size == 0 {
            return;
        }
        let index = (self.short_term_write_index % self.max_short_term_history_size) as usize;
        self.short_term_energy_history[index] = in_short_term_energy;
        self.short_term_write_index += 1;
        self.short_term_history_size =
            (self.short_term_history_size + 1).min(self.max_short_term_history_size);
    }

    /// Calculate the gated loudness range in LKFS.
    fn calculate_loudness_range(&self) -> Option<(f32, f32)> {
        if self.short_term_history_size == 0 {
            return None;
        }
        let start_index = self.short_term_write_index - self.short_term_history_size;
        let end_index = self.short_term_write_index;
        let reference_energy = calculate_gated_average_from_history(
            &self.short_term_energy_history,
            start_index as i32,
            end_index as i32,
            1,
            ABSOLUTE_THRESHOLD_ENERGY,
        );
        let relative_gate_energy =
            (reference_energy * RELATIVE_THRESHOLD_ENERGY).max(ABSOLUTE_THRESHOLD_ENERGY);
        let mut gated_loudness = Vec::new();
        for index in start_index..end_index {
            let energy = history_get(&self.short_term_energy_history, index as i32);
            if energy >= relative_gate_energy {
                gated_loudness.push(FLoudnessAnalyzer::convert_perceptual_energy_to_lkfs(energy));
            }
        }
        if gated_loudness.is_empty() {
            return None;
        }
        gated_loudness.sort_by(f32::total_cmp);
        let right = gated_loudness.len() - 1;
        let lower_ordinal = ((10 * right) as f32 / 100.0).round() as usize;
        let upper_ordinal = ((95 * right) as f32 / 100.0).round() as usize;
        Some((
            gated_loudness[lower_ordinal.min(right)],
            gated_loudness[upper_ordinal.min(right)],
        ))
    }
}

/// Multi-channel LKFS analyzer.
pub struct FLKFSAnalyzer {
    settings: FLKFSAnalyzerSettings,
    num_channels: i32,
    sample_rate: f32,
    num_analyzed_buffers: i32,
    num_energy_history: i32,
    num_sliding_window_hop_frames: i32,
    num_analysis_hop_windows: i32,
    num_analysis_windows: i32,
    num_short_term_history_results: i32,
    num_integrated_history_results: i32,
    num_integrated_hop_history_results: i32,
    channel_perceptual_energy: Vec<f32>,
    overall_perceptual_energy: Vec<f32>,
    aggregate_loudness_stats: BTreeMap<i32, FAggregateLoudnessStats>,
    loudness_range_state_per_channel: BTreeMap<i32, FLoudnessRange>,
    channel_energy_history: Vec<f32>,
    overall_energy_history: Vec<f32>,
    internal_buffer: TSlidingBuffer<f32>,
    loudness_analyzer: FMultichannelLoudnessAnalyzer,
}

impl FLKFSAnalyzer {
    /// Index used for the overall loudness channel.
    pub const CHANNEL_INDEX_OVERALL: i32 = -1;

    /// Create an analyzer with an injected FFT backend.
    pub fn with_fft(
        in_num_channels: i32,
        in_sample_rate: f32,
        in_settings: FLKFSAnalyzerSettings,
        fft_algorithm: Option<Box<dyn IFFTAlgorithm>>,
    ) -> Self {
        assert!(in_num_channels > 0, "Channel count must be positive");
        assert!(in_sample_rate > 0.0, "Sample rate must be positive");
        assert!(in_settings.short_term_loudness_duration > 0.0);
        assert!(in_settings.integrated_loudness_duration > 0.0);
        assert!(in_settings.integrated_loudness_analysis_period > 0.0);
        let loudness_analyzer = FMultichannelLoudnessAnalyzer::with_fft(
            in_sample_rate,
            in_settings.loudness_analyzer_settings.clone(),
            fft_algorithm,
        );
        let num_sliding_window_frames = loudness_analyzer.get_settings().window_size.max(1);
        let num_analysis_frames =
            (in_settings.analysis_window_duration * in_sample_rate).ceil() as i32;
        let num_analysis_hop_frames = (in_settings.analysis_period * in_sample_rate).ceil() as i32;
        let (num_sliding_window_hop_frames, num_analysis_hop_windows) =
            tune_sliding_window_hop_size(num_analysis_hop_frames, num_sliding_window_frames);
        let num_analysis_windows = ((num_analysis_frames - num_sliding_window_frames / 2)
            / num_sliding_window_hop_frames.max(1))
            + 1;
        let num_analysis_windows = num_analysis_windows.max(1);
        let num_sliding_window_samples = num_sliding_window_frames * in_num_channels;
        let num_sliding_window_hop_samples = num_sliding_window_hop_frames * in_num_channels;
        let internal_buffer =
            TSlidingBuffer::new(num_sliding_window_samples, num_sliding_window_hop_samples);
        let num_result_hop_frames =
            num_analysis_hop_windows.max(1) * num_sliding_window_hop_frames.max(1);
        let ceil_div = |numerator: i32, denominator: i32| -> i32 {
            (numerator + denominator - 1) / denominator
        };
        let num_short_term_history_results = ceil_div(
            (in_settings.short_term_loudness_duration * in_sample_rate) as i32,
            num_result_hop_frames,
        )
        .max(1);
        let num_integrated_history_results = ceil_div(
            (in_settings.integrated_loudness_duration * in_sample_rate) as i32,
            num_result_hop_frames,
        )
        .max(1);
        let num_integrated_hop_history_results = ceil_div(
            (in_settings.integrated_loudness_analysis_period * in_sample_rate) as i32,
            num_result_hop_frames,
        )
        .max(1);
        let max_history = num_integrated_history_results.max(num_short_term_history_results);
        let mut aggregate_loudness_stats = BTreeMap::new();
        for channel in 0..in_num_channels {
            aggregate_loudness_stats.insert(channel, FAggregateLoudnessStats::default());
        }
        aggregate_loudness_stats.insert(
            Self::CHANNEL_INDEX_OVERALL,
            FAggregateLoudnessStats::default(),
        );
        let mut loudness_range_state_per_channel = BTreeMap::new();
        if in_settings.b_calculate_per_channel_loudness_range {
            for channel in 0..in_num_channels {
                loudness_range_state_per_channel.insert(
                    channel,
                    FLoudnessRange::new(num_integrated_history_results as u32),
                );
            }
        }
        if in_settings.b_calculate_overall_loudness_range {
            loudness_range_state_per_channel.insert(
                Self::CHANNEL_INDEX_OVERALL,
                FLoudnessRange::new(num_integrated_history_results as u32),
            );
        }
        Self {
            settings: in_settings,
            num_channels: in_num_channels,
            sample_rate: in_sample_rate,
            num_analyzed_buffers: 0,
            num_energy_history: 0,
            num_sliding_window_hop_frames,
            num_analysis_hop_windows,
            num_analysis_windows,
            num_short_term_history_results,
            num_integrated_history_results,
            num_integrated_hop_history_results,
            channel_perceptual_energy: vec![0.0; (in_num_channels * num_analysis_windows) as usize],
            overall_perceptual_energy: vec![0.0; num_analysis_windows as usize],
            aggregate_loudness_stats,
            loudness_range_state_per_channel,
            channel_energy_history: vec![0.0; (max_history * in_num_channels) as usize],
            overall_energy_history: vec![0.0; max_history as usize],
            internal_buffer,
            loudness_analyzer,
        }
    }

    /// Create an analyzer using the default FFT factory.
    pub fn new(
        in_num_channels: i32,
        in_sample_rate: f32,
        in_settings: FLKFSAnalyzerSettings,
    ) -> Self {
        let fft = FFFTFactory::new_fft_for_log2_size(ceil_log2(
            in_settings.loudness_analyzer_settings.fft_size,
        ));
        Self::with_fft(in_num_channels, in_sample_rate, in_settings, fft)
    }

    /// Return the analyzer settings.
    pub fn get_settings(&self) -> &FLKFSAnalyzerSettings {
        &self.settings
    }

    /// Return the number of audio frames between consecutive results.
    pub fn get_num_frames_per_result(&self) -> i32 {
        self.num_analysis_hop_windows * self.num_sliding_window_hop_frames
    }

    /// Set per-channel BS.1770 weights.
    pub fn set_channel_weights(&mut self, in_channel_weights: &[f32]) {
        self.loudness_analyzer
            .set_channel_weights(in_channel_weights);
    }

    /// Analyze interleaved audio and append LKFS results.
    pub fn analyze(&mut self, in_audio: &[f32], out_lkfs_results: &mut FLKFSAnalyzerResults) {
        let windows: Vec<Vec<f32>> = TSlidingWindow::new(&self.internal_buffer, in_audio, false)
            .windows()
            .collect();
        for window in windows {
            self.analyze_window(&window);
            if self.num_analyzed_buffers >= self.num_analysis_windows
                && (self.num_analyzed_buffers - self.num_analysis_windows)
                    % self.num_analysis_hop_windows
                    == 0
            {
                self.add_current_loudness_data_to_result(out_lkfs_results);
            }
        }
        self.internal_buffer.store_for_future_windows(in_audio);
    }

    /// Discard all analyzed audio and history.
    pub fn reset(&mut self) {
        self.internal_buffer.reset();
        self.num_analyzed_buffers = 0;
        self.num_energy_history = 0;
        self.channel_perceptual_energy.fill(0.0);
        self.overall_perceptual_energy.fill(0.0);
        for stats in self.aggregate_loudness_stats.values_mut() {
            *stats = FAggregateLoudnessStats::default();
        }
        for range in self.loudness_range_state_per_channel.values_mut() {
            range.reset();
        }
    }

    /// Analyze one interleaved sliding window.
    fn analyze_window(&mut self, in_window: &[f32]) {
        let wrapped_window_idx = self.num_analyzed_buffers % self.num_analysis_windows;
        let write_pos = wrapped_window_idx * self.num_channels;
        let (slot, channel_slice) = self
            .channel_perceptual_energy
            .split_at_mut(write_pos as usize);
        let channel_slice = &mut channel_slice[..self.num_channels as usize];
        let overall = self.loudness_analyzer.calculate_perceptual_energy(
            in_window,
            self.num_channels,
            channel_slice,
        );
        let _ = slot;
        self.overall_perceptual_energy[wrapped_window_idx as usize] = overall;
        self.num_analyzed_buffers += 1;
    }

    /// Append the current loudness data to the result object.
    fn add_current_loudness_data_to_result(&mut self, out_result: &mut FLKFSAnalyzerResults) {
        self.add_current_loudness_data_to_history();
        self.update_aggregate_loudness_stats();
        let center_frame_pos = ((2 * self.num_analyzed_buffers - self.num_analysis_windows)
            * self.num_sliding_window_hop_frames
            + self.loudness_analyzer.get_settings().window_size)
            / 2;
        let timestamp = center_frame_pos as f32 / self.sample_rate;
        for channel_idx in 0..self.num_channels {
            let history_index = (self.num_energy_history - 1) * self.num_channels + channel_idx;
            let energy = ring_get(&self.channel_energy_history, history_index);
            let stats = self
                .aggregate_loudness_stats
                .get(&channel_idx)
                .cloned()
                .unwrap_or_default();
            out_result.add(FLKFSResult {
                channel: channel_idx,
                timestamp,
                energy,
                loudness: FLoudnessAnalyzer::convert_perceptual_energy_to_lkfs(energy),
                short_term_loudness: stats.short_term_loudness,
                integrated_loudness: stats.integrated_loudness,
                gated_loudness: stats.gated_loudness,
                loudness_range: stats.loudness_range,
            });
        }
        let history_index = self.num_energy_history - 1;
        let energy = ring_get(&self.overall_energy_history, history_index);
        let stats = self
            .aggregate_loudness_stats
            .get(&Self::CHANNEL_INDEX_OVERALL)
            .cloned()
            .unwrap_or_default();
        out_result.add(FLKFSResult {
            channel: Self::CHANNEL_INDEX_OVERALL,
            timestamp,
            energy,
            loudness: FLoudnessAnalyzer::convert_perceptual_energy_to_lkfs(energy),
            short_term_loudness: stats.short_term_loudness,
            integrated_loudness: stats.integrated_loudness,
            gated_loudness: stats.gated_loudness,
            loudness_range: stats.loudness_range,
        });
    }

    /// Add the current analysis-window energies to the history buffers.
    fn add_current_loudness_data_to_history(&mut self) {
        for channel_idx in 0..self.num_channels {
            let mut perceptual_energy = 0.0f32;
            for position in (channel_idx as usize..self.channel_perceptual_energy.len())
                .step_by(self.num_channels as usize)
            {
                perceptual_energy += self.channel_perceptual_energy[position];
            }
            perceptual_energy /= self.num_analysis_windows as f32;
            ring_set(
                &mut self.channel_energy_history,
                self.num_channels * self.num_energy_history + channel_idx,
                perceptual_energy,
            );
        }
        let mut perceptual_energy = 0.0f32;
        for value in self
            .overall_perceptual_energy
            .iter()
            .take(self.num_analysis_windows as usize)
        {
            perceptual_energy += *value;
        }
        perceptual_energy /= self.num_analysis_windows as f32;
        ring_set(
            &mut self.overall_energy_history,
            self.num_energy_history,
            perceptual_energy,
        );
        self.num_energy_history += 1;
    }

    /// Update short-term, integrated, gated and range statistics.
    fn update_aggregate_loudness_stats(&mut self) {
        let update_integrated_loudness = self.num_energy_history == 1
            || self.num_energy_history % self.num_integrated_hop_history_results == 0;
        for channel_idx in 0..self.num_channels {
            let mut stats = self
                .aggregate_loudness_stats
                .remove(&channel_idx)
                .unwrap_or_default();
            let mut range = self.loudness_range_state_per_channel.remove(&channel_idx);
            update_aggregate_for_history(
                &self.channel_energy_history,
                FUpdateHistoryParams {
                    num_energy_history: self.num_energy_history,
                    offset: channel_idx,
                    stride: self.num_channels,
                    num_short_term_history_results: self.num_short_term_history_results,
                    num_integrated_history_results: self.num_integrated_history_results,
                    update_integrated_loudness,
                },
                &mut stats,
                range.as_mut(),
            );
            self.aggregate_loudness_stats.insert(channel_idx, stats);
            if let Some(range) = range {
                self.loudness_range_state_per_channel
                    .insert(channel_idx, range);
            }
        }
        let mut stats = self
            .aggregate_loudness_stats
            .remove(&Self::CHANNEL_INDEX_OVERALL)
            .unwrap_or_default();
        let mut range = self
            .loudness_range_state_per_channel
            .remove(&Self::CHANNEL_INDEX_OVERALL);
        update_aggregate_for_history(
            &self.overall_energy_history,
            FUpdateHistoryParams {
                num_energy_history: self.num_energy_history,
                offset: 0,
                stride: 1,
                num_short_term_history_results: self.num_short_term_history_results,
                num_integrated_history_results: self.num_integrated_history_results,
                update_integrated_loudness,
            },
            &mut stats,
            range.as_mut(),
        );
        self.aggregate_loudness_stats
            .insert(Self::CHANNEL_INDEX_OVERALL, stats);
        if let Some(range) = range {
            self.loudness_range_state_per_channel
                .insert(Self::CHANNEL_INDEX_OVERALL, range);
        }
    }
}

/// Parameters used when updating aggregate stats from one history buffer.
struct FUpdateHistoryParams {
    num_energy_history: i32,
    offset: i32,
    stride: i32,
    num_short_term_history_results: i32,
    num_integrated_history_results: i32,
    update_integrated_loudness: bool,
}

/// Update aggregate stats from one energy history buffer.
fn update_aggregate_for_history(
    in_history: &[f32],
    params: FUpdateHistoryParams,
    out_stats: &mut FAggregateLoudnessStats,
    loudness_range: Option<&mut FLoudnessRange>,
) {
    let num_energy_history = params.num_energy_history;
    let in_offset = params.offset;
    let in_stride = params.stride;
    let end_index = num_energy_history * in_stride + in_offset;
    let short_term_start_index =
        in_offset + (num_energy_history - params.num_short_term_history_results).max(0) * in_stride;
    let short_term_average_energy =
        calculate_average_from_history(in_history, short_term_start_index, end_index, in_stride);
    out_stats.short_term_loudness =
        FLoudnessAnalyzer::convert_perceptual_energy_to_lkfs(short_term_average_energy);
    if params.update_integrated_loudness {
        let long_term_start_index = in_offset
            + (num_energy_history - params.num_integrated_history_results).max(0) * in_stride;
        let integrated_energy =
            calculate_average_from_history(in_history, long_term_start_index, end_index, in_stride);
        out_stats.integrated_loudness =
            FLoudnessAnalyzer::convert_perceptual_energy_to_lkfs(integrated_energy);
        out_stats.gated_loudness = calculate_gated_loudness_from_history(
            in_history,
            long_term_start_index,
            end_index,
            in_stride,
        );
    }
    if let Some(range) = loudness_range {
        range.add_short_term_energy_measurement(short_term_average_energy);
        if params.update_integrated_loudness {
            out_stats.loudness_range = range.calculate_loudness_range();
        }
    }
}

/// Read a ring-buffer element by unwrapped index.
fn ring_get(history: &[f32], index: i32) -> f32 {
    if history.is_empty() || index < 0 {
        return 0.0;
    }
    history[index as usize % history.len()]
}

/// Write a ring-buffer element by unwrapped index.
fn ring_set(history: &mut [f32], index: i32, value: f32) {
    if history.is_empty() || index < 0 {
        return;
    }
    let slot = index as usize % history.len();
    history[slot] = value;
}

/// Return a wrapped history value at an unwrapped index.
fn history_get(history: &[f32], index: i32) -> f32 {
    if history.is_empty() {
        return 0.0;
    }
    history[index.rem_euclid(history.len() as i32) as usize]
}

/// Calculate the average of a strided history range.
fn calculate_average_from_history(
    in_history: &[f32],
    in_start_index: i32,
    in_end_index: i32,
    in_stride: i32,
) -> f32 {
    let stride = in_stride.max(1);
    let num = (in_end_index - in_start_index) / stride;
    if num <= 0 {
        return 0.0;
    }
    let mut accum = 0.0f32;
    let mut index = in_start_index;
    while index < in_end_index {
        accum += history_get(in_history, index);
        index += stride;
    }
    accum / num as f32
}

/// Calculate the average of a strided history range above a gate.
fn calculate_gated_average_from_history(
    in_history: &[f32],
    in_start_index: i32,
    in_end_index: i32,
    in_stride: i32,
    in_gate: f32,
) -> f32 {
    let stride = in_stride.max(1);
    let mut accum = 0.0f32;
    let mut num = 0i32;
    let mut index = in_start_index;
    while index < in_end_index {
        let value = history_get(in_history, index);
        if value > in_gate {
            accum += value;
            num += 1;
        }
        index += stride;
    }
    if num > 0 { accum / num as f32 } else { 0.0 }
}

/// Calculate gated loudness with the two-pass BS.1770 gate.
fn calculate_gated_loudness_from_history(
    in_history: &[f32],
    in_start_index: i32,
    in_end_index: i32,
    in_stride: i32,
) -> f32 {
    let init_threshold_energy = 10.0f32.powf((-70.0 + 0.691) / 10.0);
    let pass1 = calculate_gated_average_from_history(
        in_history,
        in_start_index,
        in_end_index,
        in_stride,
        init_threshold_energy,
    );
    let new_threshold = pass1 * 0.1;
    let pass2 = calculate_gated_average_from_history(
        in_history,
        in_start_index,
        in_end_index,
        in_stride,
        new_threshold,
    );
    FLoudnessAnalyzer::convert_perceptual_energy_to_lkfs(pass2)
}
