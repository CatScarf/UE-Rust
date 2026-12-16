use crate::audio_fft::{EWindowType, ceil_log2};
use crate::block_correlator::{FBlockCorrelator, FBlockCorrelatorSettings};
use crate::circular_audio_buffer::TCircularAudioBuffer;
use crate::dsp;
use crate::fft_algorithm::{FFFTFactory, IFFTAlgorithm};
use crate::filter::{EBiquadFilter, FBiquadFilter};

const DELAY_BAND_HIGH_PASS_HZ: f32 = 80.0;
const DELAY_BAND_LOW_PASS_HZ: f32 = 4000.0;
const HISTORY_HEADROOM_SAMPLES: i32 = 4096;
const UE_DOUBLE_SMALL_NUMBER: f64 = 1.0e-16;

/// Settings for the reference-to-microphone delay estimator.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FSettings {
    pub sample_rate: f32,
    pub max_delay_ms: f32,
    pub min_delay_ms: f32,
    pub acquire_window_seconds: f32,
    pub decimation_factor: i32,
    pub min_peak_to_median: f32,
    pub min_abs_ncc: f32,
    pub reattempt_interval_seconds: f32,
    pub give_up_seconds: f32,
}

impl Default for FSettings {
    /// Create the engine default estimator settings.
    fn default() -> Self {
        Self {
            sample_rate: 48000.0,
            max_delay_ms: 500.0,
            min_delay_ms: 3.0,
            acquire_window_seconds: 3.0,
            decimation_factor: 4,
            min_peak_to_median: 6.0,
            min_abs_ncc: 0.1,
            reattempt_interval_seconds: 0.5,
            give_up_seconds: 30.0,
        }
    }
}

/// Lifecycle state of the delay estimator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EState {
    Acquiring,
    Locked,
}

/// One-shot reference-to-microphone delay estimator with confidence gating.
pub struct FReferenceDelayEstimator {
    settings: FSettings,
    analysis_sample_rate: f32,
    window_samples: i32,
    min_lag_samples: i32,
    max_lag_samples: i32,
    reattempt_samples: i32,
    give_up_samples: i32,
    history_capacity: i32,
    mic_high_pass: FBiquadFilter,
    mic_low_pass: FBiquadFilter,
    ref_high_pass: FBiquadFilter,
    ref_low_pass: FBiquadFilter,
    correlator: FBlockCorrelator,
    input_sample_counter: i64,
    mic_history: TCircularAudioBuffer<f32>,
    ref_history: TCircularAudioBuffer<f32>,
    decimated_since_last_attempt: i32,
    total_decimated_processed: i64,
    b_gave_up: bool,
    mic_filtered: Vec<f32>,
    ref_filtered: Vec<f32>,
    mic_decimated: Vec<f32>,
    ref_decimated: Vec<f32>,
    mic_window: Vec<f32>,
    ref_window: Vec<f32>,
    correlation_out: Vec<f32>,
    state: EState,
    locked_delay_ms: f32,
    last_confidence: f32,
}

/// Compute the block correlator log2 input length needed for in_settings.
fn correlator_log2_block_size(in_settings: &FSettings) -> i32 {
    let decimation = in_settings.decimation_factor.max(1);
    let analysis_sample_rate = (in_settings.sample_rate / decimation as f32).max(1.0);
    let ms_to_samples = analysis_sample_rate / 1000.0;
    let window_samples = (in_settings.acquire_window_seconds * analysis_sample_rate)
        .round()
        .max(1.0) as i32;
    let min_lag_samples = (in_settings.min_delay_ms * ms_to_samples).round().max(1.0) as i32;
    let max_lag_samples = (in_settings.max_delay_ms * ms_to_samples)
        .round()
        .max((min_lag_samples + 1) as f32) as i32;
    ceil_log2(window_samples + max_lag_samples).max(1)
}

impl FReferenceDelayEstimator {
    /// Create a delay estimator using the default FFT factory.
    pub fn new(in_settings: FSettings) -> Self {
        let log2_fft_size = correlator_log2_block_size(&in_settings) + 1;
        Self::with_fft(
            in_settings,
            FFFTFactory::new_fft_for_log2_size(log2_fft_size),
        )
    }

    /// Create an estimator with an optional explicit FFT backend.
    pub fn with_fft(in_settings: FSettings, fft_algorithm: Option<Box<dyn IFFTAlgorithm>>) -> Self {
        let decimation = in_settings.decimation_factor.max(1);
        let analysis_sample_rate = (in_settings.sample_rate / decimation as f32).max(1.0);
        let ms_to_samples = analysis_sample_rate / 1000.0;
        let window_samples = (in_settings.acquire_window_seconds * analysis_sample_rate)
            .round()
            .max(1.0) as i32;
        let min_lag_samples = (in_settings.min_delay_ms * ms_to_samples).round().max(1.0) as i32;
        let max_lag_samples = (in_settings.max_delay_ms * ms_to_samples)
            .round()
            .max((min_lag_samples + 1) as f32) as i32;
        let reattempt_samples = (in_settings.reattempt_interval_seconds * analysis_sample_rate)
            .round()
            .max(1.0) as i32;
        let give_up_samples =
            window_samples.max((in_settings.give_up_seconds * analysis_sample_rate).round() as i32);
        let correlator_settings = FBlockCorrelatorSettings {
            log2_num_values_in_block: ceil_log2(window_samples + max_lag_samples).max(1),
            window_type: EWindowType::None,
            b_do_normalize: false,
        };
        let correlator = FBlockCorrelator::new(correlator_settings, fft_algorithm);
        let correlator_block_samples = correlator.get_num_input_values();
        let mut mic_high_pass = FBiquadFilter::new();
        mic_high_pass.init(
            in_settings.sample_rate,
            1,
            EBiquadFilter::ButterworthHighPass,
            DELAY_BAND_HIGH_PASS_HZ,
            1.0,
            0.0,
        );
        let mut mic_low_pass = FBiquadFilter::new();
        mic_low_pass.init(
            in_settings.sample_rate,
            1,
            EBiquadFilter::ButterworthLowPass,
            DELAY_BAND_LOW_PASS_HZ,
            1.0,
            0.0,
        );
        let mut ref_high_pass = FBiquadFilter::new();
        ref_high_pass.init(
            in_settings.sample_rate,
            1,
            EBiquadFilter::ButterworthHighPass,
            DELAY_BAND_HIGH_PASS_HZ,
            1.0,
            0.0,
        );
        let mut ref_low_pass = FBiquadFilter::new();
        ref_low_pass.init(
            in_settings.sample_rate,
            1,
            EBiquadFilter::ButterworthLowPass,
            DELAY_BAND_LOW_PASS_HZ,
            1.0,
            0.0,
        );
        let history_capacity = window_samples + HISTORY_HEADROOM_SAMPLES;
        let mic_history = TCircularAudioBuffer::new(history_capacity as u32);
        let ref_history = TCircularAudioBuffer::new(history_capacity as u32);
        let correlation_out = vec![0.0; correlator.get_num_output_values().max(0) as usize];
        Self {
            settings: in_settings,
            analysis_sample_rate,
            window_samples,
            min_lag_samples,
            max_lag_samples,
            reattempt_samples,
            give_up_samples,
            history_capacity,
            mic_high_pass,
            mic_low_pass,
            ref_high_pass,
            ref_low_pass,
            correlator,
            input_sample_counter: 0,
            mic_history,
            ref_history,
            decimated_since_last_attempt: 0,
            total_decimated_processed: 0,
            b_gave_up: false,
            mic_filtered: Vec::new(),
            ref_filtered: Vec::new(),
            mic_decimated: Vec::new(),
            ref_decimated: Vec::new(),
            mic_window: vec![0.0; correlator_block_samples.max(0) as usize],
            ref_window: vec![0.0; correlator_block_samples.max(0) as usize],
            correlation_out,
            state: EState::Acquiring,
            locked_delay_ms: 0.0,
            last_confidence: 0.0,
        }
    }

    /// Clear estimator history and return to acquiring.
    pub fn reset(&mut self) {
        self.mic_high_pass.reset();
        self.mic_low_pass.reset();
        self.ref_high_pass.reset();
        self.ref_low_pass.reset();
        self.mic_history.set_capacity(self.history_capacity as u32);
        self.ref_history.set_capacity(self.history_capacity as u32);
        self.input_sample_counter = 0;
        self.decimated_since_last_attempt = 0;
        self.total_decimated_processed = 0;
        self.b_gave_up = false;
        self.state = EState::Acquiring;
        self.locked_delay_ms = 0.0;
        self.last_confidence = 0.0;
    }

    /// Process one block of microphone and reference audio.
    pub fn process_block(&mut self, in_mic: &[f32], in_reference: &[f32], in_num_samples: i32) {
        if self.state == EState::Locked || self.b_gave_up || in_num_samples <= 0 {
            return;
        }
        let num_samples = (in_num_samples as usize)
            .min(in_mic.len())
            .min(in_reference.len());
        if num_samples == 0 {
            return;
        }
        self.mic_filtered.resize(num_samples, 0.0);
        self.ref_filtered.resize(num_samples, 0.0);
        self.mic_high_pass
            .process_audio(&in_mic[..num_samples], &mut self.mic_filtered);
        self.mic_low_pass
            .process_audio_in_place(&mut self.mic_filtered);
        self.ref_high_pass
            .process_audio(&in_reference[..num_samples], &mut self.ref_filtered);
        self.ref_low_pass
            .process_audio_in_place(&mut self.ref_filtered);
        let decimation = self.settings.decimation_factor.max(1) as i64;
        self.mic_decimated.clear();
        self.ref_decimated.clear();
        let first_kept = (decimation - (self.input_sample_counter % decimation)) % decimation;
        for index in (first_kept as usize..num_samples).step_by(decimation as usize) {
            self.mic_decimated.push(self.mic_filtered[index]);
            self.ref_decimated.push(self.ref_filtered[index]);
        }
        self.input_sample_counter += num_samples as i64;
        let num_decimated = self.mic_decimated.len();
        if num_decimated == 0 {
            return;
        }
        let num_to_keep = num_decimated.min(self.window_samples.max(0) as usize);
        let source_offset = num_decimated - num_to_keep;
        let overflow = self.mic_history.num() as i32 + num_to_keep as i32 - self.window_samples;
        if overflow > 0 {
            self.mic_history.pop_count(overflow as u32);
            self.ref_history.pop_count(overflow as u32);
        }
        self.mic_history
            .push_slice(&self.mic_decimated[source_offset..source_offset + num_to_keep]);
        self.ref_history
            .push_slice(&self.ref_decimated[source_offset..source_offset + num_to_keep]);
        self.decimated_since_last_attempt += num_decimated as i32;
        self.total_decimated_processed += num_decimated as i64;
        if self.mic_history.num() as i32 >= self.window_samples
            && self.decimated_since_last_attempt >= self.reattempt_samples
        {
            self.decimated_since_last_attempt = 0;
            self.attempt_acquire();
        }
        if self.state == EState::Acquiring
            && self.total_decimated_processed >= self.give_up_samples as i64
        {
            self.b_gave_up = true;
        }
    }

    /// Return whether the estimator is acquiring or locked.
    pub fn get_state(&self) -> EState {
        self.state
    }

    /// Return whether the estimator has locked a delay.
    pub fn is_locked(&self) -> bool {
        self.state == EState::Locked
    }

    /// Return the locked reference-to-microphone delay in milliseconds.
    pub fn get_locked_delay_ms(&self) -> f32 {
        self.locked_delay_ms
    }

    /// Return the peak-to-median confidence of the last correlation attempt.
    pub fn get_confidence(&self) -> f32 {
        self.last_confidence
    }

    /// Run one correlation attempt over the accumulated window.
    fn attempt_acquire(&mut self) {
        self.mic_window.fill(0.0);
        self.ref_window.fill(0.0);
        self.mic_history.peek_slice(&mut self.mic_window);
        self.ref_history.peek_slice(&mut self.ref_window);
        self.correlator.cross_correlate(
            &self.mic_window,
            &self.ref_window,
            &mut self.correlation_out,
        );
        let mut peak_lag = self.min_lag_samples;
        let mut peak_value = -f32::MAX;
        for lag in self.min_lag_samples..=self.max_lag_samples {
            let value = self
                .correlation_out
                .get(lag.max(0) as usize)
                .copied()
                .unwrap_or(0.0);
            if value > peak_value {
                peak_value = value;
                peak_lag = lag;
            }
        }
        if peak_value <= 0.0 {
            return;
        }
        let num_lags = (self.max_lag_samples - self.min_lag_samples + 1).max(0) as usize;
        let mut abs_lags = Vec::with_capacity(num_lags);
        for offset in 0..num_lags {
            let index = self.min_lag_samples as usize + offset;
            abs_lags.push(
                self.correlation_out
                    .get(index)
                    .copied()
                    .unwrap_or(0.0)
                    .abs(),
            );
        }
        abs_lags.sort_by(f32::total_cmp);
        let median = abs_lags
            .get(num_lags / 2)
            .copied()
            .unwrap_or(0.0)
            .max(dsp::SMALL_NUMBER);
        let confidence = peak_value / median;
        self.last_confidence = confidence;
        let overlap_count = self.window_samples - peak_lag;
        let mut dot_product = 0.0f64;
        let mut ref_energy = 0.0f64;
        let mut mic_energy = 0.0f64;
        for index in 0..overlap_count.max(0) {
            let reference = self.ref_window.get(index as usize).copied().unwrap_or(0.0);
            let mic = self
                .mic_window
                .get((index + peak_lag) as usize)
                .copied()
                .unwrap_or(0.0);
            dot_product += reference as f64 * mic as f64;
            ref_energy += reference as f64 * reference as f64;
            mic_energy += mic as f64 * mic as f64;
        }
        let denominator = (ref_energy * mic_energy).max(UE_DOUBLE_SMALL_NUMBER).sqrt();
        let normalized_correlation = (dot_product / denominator) as f32;
        if confidence >= self.settings.min_peak_to_median
            && normalized_correlation.abs() >= self.settings.min_abs_ncc
        {
            self.locked_delay_ms = 1000.0 * peak_lag as f32 / self.analysis_sample_rate;
            self.state = EState::Locked;
        }
    }
}
