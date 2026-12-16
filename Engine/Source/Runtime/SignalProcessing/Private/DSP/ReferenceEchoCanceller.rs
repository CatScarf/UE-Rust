use crate::audio_fft::{EWindowType, FWindow};
use crate::fft_algorithm::{FFFTFactory, IFFTAlgorithm};
use crate::integer_delay::FIntegerDelay;
use crate::reference_delay_estimator::{FReferenceDelayEstimator, FSettings as EstimatorSettings};
use crate::sliding_window::{TSlidingBuffer, TSlidingWindow};
use std::collections::VecDeque;

const SMALL_NUMBER: f32 = 1.0e-8;

/// Settings for the per-bin complex-Wiener reference echo canceller.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FSettings {
    pub log2_fft_size: i32,
    pub hop_size: i32,
    pub sample_rate: f32,
    pub reference_delay_ms: f32,
    pub b_auto_align_delay: bool,
    pub max_delay_ms: f32,
    pub acquire_window_seconds: f32,
    pub delay_min_peak_to_median: f32,
    pub delay_min_abs_ncc: f32,
    pub wiener_smoothing_time_constant_ms: f32,
    pub wiener_epsilon: f32,
    pub b_batch_estimation: bool,
    pub b_enable_residual_suppression: bool,
    pub detector_time_constant_ms: f32,
    pub gate_floor: f32,
    pub gate_warmup_ms: f32,
    pub leakage_time_constant_ms: f32,
    pub leakage_learn_coherence: f32,
    pub power_time_constant_ms: f32,
    pub gain_smoothing_time_constant_ms: f32,
    pub res_vocal_lo_hz: f32,
    pub res_vocal_hi_hz: f32,
    pub residual_suppression_strength: f32,
}

impl Default for FSettings {
    /// Create the engine default echo canceller settings.
    fn default() -> Self {
        Self {
            log2_fft_size: 10,
            hop_size: 256,
            sample_rate: 48000.0,
            reference_delay_ms: 0.0,
            b_auto_align_delay: false,
            max_delay_ms: 500.0,
            acquire_window_seconds: 3.0,
            delay_min_peak_to_median: 6.0,
            delay_min_abs_ncc: 0.1,
            wiener_smoothing_time_constant_ms: 200.0,
            wiener_epsilon: 1.0e-6,
            b_batch_estimation: false,
            b_enable_residual_suppression: false,
            detector_time_constant_ms: 300.0,
            gate_floor: 0.05,
            gate_warmup_ms: 600.0,
            leakage_time_constant_ms: 500.0,
            leakage_learn_coherence: 0.40,
            power_time_constant_ms: 60.0,
            gain_smoothing_time_constant_ms: 50.0,
            res_vocal_lo_hz: 200.0,
            res_vocal_hi_hz: 3000.0,
            residual_suppression_strength: 0.5,
        }
    }
}

/// Complex-Wiener echo canceller with optional residual suppression and delay estimation.
pub struct FReferenceEchoCanceller {
    settings: FSettings,
    fft_size: i32,
    hop_size: i32,
    fft: Option<Box<dyn IFFTAlgorithm>>,
    analysis_window: FWindow,
    ola_norm_scale: f32,
    reference_delay: FIntegerDelay,
    delay_estimator: Option<FReferenceDelayEstimator>,
    b_cancellation_active: bool,
    delayed_ref: Vec<f32>,
    mic_sliding_buffer: TSlidingBuffer<f32>,
    ref_sliding_buffer: TSlidingBuffer<f32>,
    mic_spectrum: Vec<f32>,
    ref_spectrum: Vec<f32>,
    cross_power_real: Vec<f32>,
    cross_power_imag: Vec<f32>,
    ref_power_smoothed: Vec<f32>,
    detector_cross_real: Vec<f32>,
    detector_cross_imag: Vec<f32>,
    detector_mic_power: Vec<f32>,
    detector_ref_power: Vec<f32>,
    detector_g2: Vec<f32>,
    leakage_rho: Vec<f32>,
    resid_power_smoothed: Vec<f32>,
    ref_power_for_res: Vec<f32>,
    gain_smoothed: Vec<f32>,
    gamma_curve: Vec<f32>,
    beta_curve: Vec<f32>,
    detector_alpha: f32,
    leakage_alpha: f32,
    res_power_alpha: f32,
    gain_alpha: f32,
    gate_warmup_blocks: i32,
    blocks_since_active: i32,
    wiener_smoothing_alpha: f32,
    ifft_out: Vec<f32>,
    ola_buffer: Vec<f32>,
    out_ready: VecDeque<f32>,
}

impl FReferenceEchoCanceller {
    /// Create a canceller with an optional injected FFT backend.
    pub fn with_fft(in_settings: FSettings, fft_algorithm: Option<Box<dyn IFFTAlgorithm>>) -> Self {
        let fft_size = 1 << in_settings.log2_fft_size.max(1);
        let hop_size = in_settings.hop_size.max(1);
        let analysis_window = FWindow::new(EWindowType::Hann, fft_size as usize, 1, true);
        let delay_capacity = delay_capacity_samples(in_settings.sample_rate);
        let delay_samples =
            reference_delay_ms_to_samples(in_settings.reference_delay_ms, in_settings.sample_rate);
        let reference_delay = FIntegerDelay::new(delay_capacity, delay_samples, 0);
        let delay_estimator = if in_settings.b_auto_align_delay {
            let est_settings = EstimatorSettings {
                sample_rate: in_settings.sample_rate,
                max_delay_ms: in_settings.max_delay_ms,
                acquire_window_seconds: in_settings.acquire_window_seconds,
                min_peak_to_median: in_settings.delay_min_peak_to_median,
                min_abs_ncc: in_settings.delay_min_abs_ncc,
                ..EstimatorSettings::default()
            };
            Some(if fft_algorithm.is_some() {
                FReferenceDelayEstimator::new(est_settings)
            } else {
                FReferenceDelayEstimator::with_fft(est_settings, None)
            })
        } else {
            None
        };
        let num_bins = fft_algorithm
            .as_ref()
            .map(|fft| fft.num_output_floats().max(0) / 2)
            .unwrap_or(0) as usize;
        let mut canceller = Self {
            settings: in_settings,
            fft_size,
            hop_size,
            fft: fft_algorithm,
            analysis_window,
            ola_norm_scale: 1.0,
            reference_delay,
            delay_estimator,
            b_cancellation_active: !in_settings.b_auto_align_delay,
            delayed_ref: Vec::new(),
            mic_sliding_buffer: TSlidingBuffer::new(fft_size, hop_size),
            ref_sliding_buffer: TSlidingBuffer::new(fft_size, hop_size),
            mic_spectrum: vec![0.0; num_bins * 2],
            ref_spectrum: vec![0.0; num_bins * 2],
            cross_power_real: vec![0.0; num_bins],
            cross_power_imag: vec![0.0; num_bins],
            ref_power_smoothed: vec![0.0; num_bins],
            detector_cross_real: vec![0.0; num_bins],
            detector_cross_imag: vec![0.0; num_bins],
            detector_mic_power: vec![0.0; num_bins],
            detector_ref_power: vec![0.0; num_bins],
            detector_g2: vec![0.0; num_bins],
            leakage_rho: vec![0.0; num_bins],
            resid_power_smoothed: vec![0.0; num_bins],
            ref_power_for_res: vec![0.0; num_bins],
            gain_smoothed: vec![1.0; num_bins],
            gamma_curve: vec![0.0; num_bins],
            beta_curve: vec![0.0; num_bins],
            detector_alpha: 0.0,
            leakage_alpha: 0.0,
            res_power_alpha: 0.0,
            gain_alpha: 0.0,
            gate_warmup_blocks: 0,
            blocks_since_active: 0,
            wiener_smoothing_alpha: 0.0,
            ifft_out: vec![0.0; fft_size as usize],
            ola_buffer: vec![0.0; fft_size as usize],
            out_ready: VecDeque::new(),
        };
        let hop_duration = hop_size as f32 / in_settings.sample_rate;
        let tau_sec = (in_settings.wiener_smoothing_time_constant_ms / 1000.0).max(1.0e-4);
        canceller.wiener_smoothing_alpha = 1.0 - (-hop_duration / tau_sec).exp();
        if in_settings.b_enable_residual_suppression {
            canceller.initialize_residual_state(num_bins, hop_duration);
        }
        canceller.prime_warmup_state();
        canceller.ola_norm_scale = canceller.compute_ola_norm_scale();
        canceller
    }

    /// Create a canceller using the default FFT factory.
    pub fn new(in_settings: FSettings) -> Self {
        let fft = FFFTFactory::new_fft_for_log2_size(in_settings.log2_fft_size.max(1));
        Self::with_fft(in_settings, fft)
    }

    /// Update the reference alignment delay.
    pub fn set_reference_delay_ms(&mut self, in_delay_ms: f32) {
        self.settings.reference_delay_ms = in_delay_ms.max(0.0);
        self.reference_delay
            .set_delay_length_samples(reference_delay_ms_to_samples(
                self.settings.reference_delay_ms,
                self.settings.sample_rate,
            ));
    }

    /// Return the input-to-output latency in samples.
    pub fn get_latency_samples(&self) -> i32 {
        self.fft_size - 1
    }

    /// Return whether the delay estimator has locked.
    pub fn is_delay_locked(&self) -> bool {
        self.delay_estimator
            .as_ref()
            .is_none_or(FReferenceDelayEstimator::is_locked)
    }

    /// Return the active alignment delay in milliseconds.
    pub fn get_locked_delay_ms(&self) -> f32 {
        self.delay_estimator
            .as_ref()
            .map(FReferenceDelayEstimator::get_locked_delay_ms)
            .unwrap_or(self.settings.reference_delay_ms)
    }

    /// Return the delay estimator confidence.
    pub fn get_delay_confidence(&self) -> f32 {
        self.delay_estimator
            .as_ref()
            .map(FReferenceDelayEstimator::get_confidence)
            .unwrap_or(0.0)
    }

    /// Clear all analysis history and output queues.
    pub fn reset(&mut self) {
        self.ola_buffer.fill(0.0);
        self.cross_power_real.fill(0.0);
        self.cross_power_imag.fill(0.0);
        self.ref_power_smoothed.fill(0.0);
        if self.settings.b_enable_residual_suppression {
            self.detector_cross_real.fill(0.0);
            self.detector_cross_imag.fill(0.0);
            self.detector_mic_power.fill(0.0);
            self.detector_ref_power.fill(0.0);
            self.detector_g2.fill(0.0);
            self.leakage_rho.fill(0.0);
            self.resid_power_smoothed.fill(0.0);
            self.ref_power_for_res.fill(0.0);
            self.gain_smoothed.fill(1.0);
        }
        self.blocks_since_active = 0;
        self.reference_delay.reset();
        self.mic_sliding_buffer.reset();
        self.ref_sliding_buffer.reset();
        self.prime_warmup_state();
        if let Some(estimator) = self.delay_estimator.as_mut() {
            estimator.reset();
        }
        self.b_cancellation_active = !self.settings.b_auto_align_delay;
    }

    /// Process one host-size chunk of mic and reference audio.
    pub fn process_audio(&mut self, in_mic: &[f32], in_reference: &[f32], out_clean: &mut [f32]) {
        let num_samples = in_mic.len().min(in_reference.len()).min(out_clean.len());
        if self.fft.is_none() {
            out_clean[..num_samples].fill(0.0);
            return;
        }
        let mut locked_delay_ms = None;
        if !self.b_cancellation_active
            && let Some(estimator) = self.delay_estimator.as_mut()
        {
            estimator.process_block(in_mic, in_reference, num_samples as i32);
            if estimator.is_locked() {
                locked_delay_ms = Some(estimator.get_locked_delay_ms());
            }
        }
        if let Some(delay_ms) = locked_delay_ms {
            self.set_reference_delay_ms(delay_ms);
            self.b_cancellation_active = true;
        }
        self.delayed_ref.resize(num_samples, 0.0);
        self.reference_delay
            .process_audio(&in_reference[..num_samples], &mut self.delayed_ref);
        let mic_windows: Vec<Vec<f32>> =
            TSlidingWindow::new(&self.mic_sliding_buffer, &in_mic[..num_samples], false)
                .windows()
                .collect();
        let ref_windows: Vec<Vec<f32>> =
            TSlidingWindow::new(&self.ref_sliding_buffer, &self.delayed_ref, false)
                .windows()
                .collect();
        for (mic_block, ref_block) in mic_windows.into_iter().zip(ref_windows) {
            self.process_one_block(&mic_block, &ref_block);
        }
        self.mic_sliding_buffer
            .store_for_future_windows(&in_mic[..num_samples]);
        self.ref_sliding_buffer
            .store_for_future_windows(&self.delayed_ref);
        let num_ready = self.out_ready.len().min(num_samples);
        for slot in &mut out_clean[..num_ready] {
            *slot = self.out_ready.pop_front().unwrap_or(0.0);
        }
        if num_ready < num_samples {
            out_clean[num_ready..num_samples].fill(0.0);
        }
    }

    /// Initialize residual-suppression curves and smoothing coefficients.
    fn initialize_residual_state(&mut self, num_bins: usize, hop_duration: f32) {
        let alpha =
            |tau_ms: f32| -> f32 { 1.0 - (-hop_duration / (tau_ms / 1000.0).max(1.0e-4)).exp() };
        self.detector_alpha = alpha(self.settings.detector_time_constant_ms);
        self.leakage_alpha = alpha(self.settings.leakage_time_constant_ms);
        self.res_power_alpha = alpha(self.settings.power_time_constant_ms);
        self.gain_alpha = alpha(self.settings.gain_smoothing_time_constant_ms);
        self.gate_warmup_blocks = (self.settings.gate_warmup_ms / 1000.0
            * self.settings.sample_rate
            / self.hop_size as f32)
            .round() as i32;
        let curve = curve_from_strength(self.settings.residual_suppression_strength);
        let bin_hz = self.settings.sample_rate / self.fft_size as f32;
        for bin in 0..num_bins {
            let freq = bin as f32 * bin_hz;
            let mut edge = 1.0f32;
            if freq >= self.settings.res_vocal_lo_hz && freq <= self.settings.res_vocal_hi_hz {
                edge = 0.0;
            } else if freq >= 150.0 && freq < self.settings.res_vocal_lo_hz {
                edge = (self.settings.res_vocal_lo_hz.log2() - freq.max(1.0).log2())
                    / (self.settings.res_vocal_lo_hz.log2() - 150.0f32.log2());
            } else if freq > self.settings.res_vocal_hi_hz && freq <= 4000.0 {
                edge = (freq.log2() - self.settings.res_vocal_hi_hz.log2())
                    / (4000.0f32.log2() - self.settings.res_vocal_hi_hz.log2());
            }
            let edge = edge.clamp(0.0, 1.0);
            self.gamma_curve[bin] =
                curve.gamma_vocal + (curve.gamma_edge - curve.gamma_vocal) * edge;
            self.beta_curve[bin] = curve.beta_vocal + (curve.beta_edge - curve.beta_vocal) * edge;
        }
    }

    /// Prime sliding buffers with leading zero padding.
    fn prime_warmup_state(&mut self) {
        let num_input_prime = (self.fft_size - self.hop_size).max(0);
        if num_input_prime > 0 {
            let zero_pad = vec![0.0f32; num_input_prime as usize];
            self.mic_sliding_buffer.store_for_future_windows(&zero_pad);
            self.ref_sliding_buffer.store_for_future_windows(&zero_pad);
        }
        self.out_ready.clear();
        for _ in 0..(self.hop_size - 1).max(0) {
            self.out_ready.push_back(0.0);
        }
    }

    /// Compute the overlap-add normalization from window sum and FFT round trip.
    fn compute_ola_norm_scale(&mut self) -> f32 {
        let Some(fft_ref) = self.fft.as_ref() else {
            return 1.0;
        };
        let output_floats = fft_ref.num_output_floats().max(0) as usize;
        let fft_size = self.fft_size as usize;
        let mut window_vals = vec![1.0f32; fft_size];
        self.analysis_window.apply_to_buffer(&mut window_vals);
        let center = self.fft_size / 2;
        let mut window_sum = 0.0f32;
        let mut k = -self.fft_size;
        while k <= self.fft_size {
            let index = center + k;
            if index >= 0 && index < self.fft_size {
                window_sum += window_vals[index as usize];
            }
            k += self.hop_size;
        }
        let mut probe = vec![0.0f32; fft_size];
        let mut probe_spec = vec![0.0f32; output_floats];
        let mut probe_back = vec![0.0f32; fft_size];
        probe[0] = 1.0;
        let Some(fft) = self.fft.as_mut() else {
            return 1.0;
        };
        fft.forward_real_to_complex(&probe, &mut probe_spec);
        fft.inverse_complex_to_real(&probe_spec, &mut probe_back);
        let round_trip = if probe_back[0].abs() > SMALL_NUMBER {
            probe_back[0]
        } else {
            1.0
        };
        let denominator = window_sum * round_trip;
        if denominator.abs() > SMALL_NUMBER {
            1.0 / denominator
        } else {
            1.0
        }
    }

    /// Cancel and synthesize one windowed analysis block.
    fn process_one_block(&mut self, in_mic_block: &[f32], in_ref_block: &[f32]) {
        let Some(fft) = self.fft.as_mut() else {
            return;
        };
        let fft_size = self.fft_size as usize;
        let mut mic_block = in_mic_block[..fft_size].to_vec();
        let mut ref_block = in_ref_block[..fft_size].to_vec();
        self.analysis_window.apply_to_buffer(&mut mic_block);
        self.analysis_window.apply_to_buffer(&mut ref_block);
        fft.forward_real_to_complex(&mic_block, &mut self.mic_spectrum);
        fft.forward_real_to_complex(&ref_block, &mut self.ref_spectrum);
        if self.b_cancellation_active {
            let num_bins = self.mic_spectrum.len() / 2;
            let alpha = self.wiener_smoothing_alpha;
            let epsilon = self.settings.wiener_epsilon;
            let batch = self.settings.b_batch_estimation;
            let residual_suppression = self.settings.b_enable_residual_suppression;
            for bin in 0..num_bins {
                let mr = self.mic_spectrum[2 * bin];
                let mi = self.mic_spectrum[2 * bin + 1];
                let rr = self.ref_spectrum[2 * bin];
                let ri = self.ref_spectrum[2 * bin + 1];
                let cross_r = mr * rr + mi * ri;
                let cross_i = mi * rr - mr * ri;
                let ref_p = rr * rr + ri * ri;
                let mut gate = 1.0f32;
                if residual_suppression {
                    self.detector_cross_real[bin] +=
                        self.detector_alpha * (cross_r - self.detector_cross_real[bin]);
                    self.detector_cross_imag[bin] +=
                        self.detector_alpha * (cross_i - self.detector_cross_imag[bin]);
                    self.detector_mic_power[bin] +=
                        self.detector_alpha * ((mr * mr + mi * mi) - self.detector_mic_power[bin]);
                    self.detector_ref_power[bin] +=
                        self.detector_alpha * (ref_p - self.detector_ref_power[bin]);
                    let g2 = ((self.detector_cross_real[bin] * self.detector_cross_real[bin]
                        + self.detector_cross_imag[bin] * self.detector_cross_imag[bin])
                        / (self.detector_mic_power[bin] * self.detector_ref_power[bin] + 1.0e-20))
                        .min(1.0);
                    self.detector_g2[bin] = g2;
                    gate = if self.blocks_since_active >= self.gate_warmup_blocks {
                        g2.max(self.settings.gate_floor)
                    } else {
                        1.0
                    };
                }
                if batch {
                    self.cross_power_real[bin] += cross_r;
                    self.cross_power_imag[bin] += cross_i;
                    self.ref_power_smoothed[bin] += ref_p;
                } else {
                    let ae = alpha * gate;
                    self.cross_power_real[bin] += ae * (cross_r - self.cross_power_real[bin]);
                    self.cross_power_imag[bin] += ae * (cross_i - self.cross_power_imag[bin]);
                    self.ref_power_smoothed[bin] += ae * (ref_p - self.ref_power_smoothed[bin]);
                }
                let inv_den = 1.0 / (self.ref_power_smoothed[bin] + epsilon);
                let hr = self.cross_power_real[bin] * inv_den;
                let hi = self.cross_power_imag[bin] * inv_den;
                let echo_r = hr * rr - hi * ri;
                let echo_i = hr * ri + hi * rr;
                self.mic_spectrum[2 * bin] = mr - echo_r;
                self.mic_spectrum[2 * bin + 1] = mi - echo_i;
            }
            if residual_suppression {
                self.apply_residual_suppression();
            }
        }
        let Some(fft) = self.fft.as_mut() else {
            return;
        };
        let fft_size = self.fft_size as usize;
        fft.inverse_complex_to_real(&self.mic_spectrum, &mut self.ifft_out);
        for i in 0..fft_size {
            self.ola_buffer[i] += self.ifft_out[i] * self.ola_norm_scale;
        }
        for i in 0..self.hop_size as usize {
            self.out_ready.push_back(self.ola_buffer[i]);
        }
        let hop = (self.hop_size as usize).min(fft_size);
        self.ola_buffer.copy_within(hop.., 0);
        self.ola_buffer[fft_size - hop..].fill(0.0);
    }

    /// Apply voice-guarded residual suppression over the post-cancellation spectrum.
    fn apply_residual_suppression(&mut self) {
        self.blocks_since_active += 1;
        let num_bins = self
            .fft
            .as_ref()
            .map(|fft| fft.num_output_floats() / 2)
            .unwrap_or(0) as usize;
        let mean_ref_p: f32 = self
            .ref_spectrum
            .as_chunks::<2>()
            .0
            .iter()
            .take(num_bins)
            .map(|pair| pair[0] * pair[0] + pair[1] * pair[1])
            .sum::<f32>();
        let epsilon = 1.0e-6 * (mean_ref_p / num_bins.max(1) as f32) + 1.0e-20;
        for bin in 0..num_bins {
            let er = self.mic_spectrum[2 * bin];
            let ei = self.mic_spectrum[2 * bin + 1];
            let rr = self.ref_spectrum[2 * bin];
            let ri = self.ref_spectrum[2 * bin + 1];
            let resid_p = er * er + ei * ei;
            let ref_p = rr * rr + ri * ri;
            self.ref_power_for_res[bin] +=
                self.res_power_alpha * (ref_p - self.ref_power_for_res[bin]);
            self.resid_power_smoothed[bin] +=
                self.res_power_alpha * (resid_p - self.resid_power_smoothed[bin]);
            if self.detector_g2[bin] > self.settings.leakage_learn_coherence {
                let inst_rho = resid_p / (self.ref_power_for_res[bin] + epsilon);
                self.leakage_rho[bin] += self.leakage_alpha * (inst_rho - self.leakage_rho[bin]);
            }
            let pecho = self.leakage_rho[bin] * self.ref_power_for_res[bin];
            let gain = self.beta_curve[bin].max(
                1.0 - self.gamma_curve[bin] * pecho / (self.resid_power_smoothed[bin] + epsilon),
            );
            self.gain_smoothed[bin] += self.gain_alpha * (gain - self.gain_smoothed[bin]);
            self.mic_spectrum[2 * bin] = er * self.gain_smoothed[bin];
            self.mic_spectrum[2 * bin + 1] = ei * self.gain_smoothed[bin];
        }
    }
}

/// Delay estimator capacity for one second of audio.
fn delay_capacity_samples(sample_rate: f32) -> usize {
    (sample_rate.ceil() as usize).max(1)
}

/// Convert a millisecond delay into a bounded integer sample count.
fn reference_delay_ms_to_samples(delay_ms: f32, sample_rate: f32) -> usize {
    let samples = (delay_ms.max(0.0) * sample_rate / 1000.0).round() as usize;
    samples.min(delay_capacity_samples(sample_rate))
}

/// Residual-suppression curve endpoints for vocal core and spectral edges.
struct FResCurveEndpoints {
    gamma_vocal: f32,
    beta_vocal: f32,
    gamma_edge: f32,
    beta_edge: f32,
}

/// Expand the 0..1 suppression strength into core and edge curve endpoints.
fn curve_from_strength(strength: f32) -> FResCurveEndpoints {
    let s = strength.clamp(0.0, 1.0);
    let (gamma_vocal, beta_vocal) = if s <= 0.5 {
        let t = s / 0.5;
        (0.4 * t, 1.0 + (0.70 - 1.0) * t)
    } else {
        let t = (s - 0.5) / 0.5;
        (0.4 + (5.0 - 0.4) * t, 0.70 + (0.05 - 0.70) * t)
    };
    FResCurveEndpoints {
        gamma_vocal,
        beta_vocal,
        gamma_edge: 5.0,
        beta_edge: 0.05,
    }
}
