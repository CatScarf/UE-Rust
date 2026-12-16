use crate::audio_channel_utils;
use crate::audio_fft::{EWindowType, FWindow, ceil_log2, get_power_spectrum_scaling};
use crate::fft_algorithm::{EFFTScaling, FFFTFactory, IFFTAlgorithm};
use std::f32::consts::PI;

/// Equal loudness curve families.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ELoudnessCurveType {
    A,
    B,
    C,
    #[default]
    D,
    K,
    None,
}

/// Loudness energy normalization methods.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ELoudnessAnalyzerScalingMethod {
    #[default]
    BackCompatible,
    Corrected,
}

/// Settings for a loudness analyzer.
#[derive(Clone, Debug, PartialEq)]
pub struct FLoudnessAnalyzerSettings {
    pub fft_size: i32,
    pub window_type: EWindowType,
    pub loudness_curve_type: ELoudnessCurveType,
    pub min_analysis_frequency: f32,
    pub max_analysis_frequency: f32,
    pub window_size: i32,
    pub scaling_method: ELoudnessAnalyzerScalingMethod,
}

impl Default for FLoudnessAnalyzerSettings {
    /// Create the engine default loudness analyzer settings.
    fn default() -> Self {
        Self {
            fft_size: 8192,
            window_type: EWindowType::Blackman,
            loudness_curve_type: ELoudnessCurveType::D,
            min_analysis_frequency: 20.0,
            max_analysis_frequency: 10000.0,
            window_size: -1,
            scaling_method: ELoudnessAnalyzerScalingMethod::BackCompatible,
        }
    }
}

/// Return the A-weighting curve value at a frequency.
pub fn get_equal_loudness_a_weight_for_frequency(freq: f32) -> f32 {
    let freq_sq = freq * freq;
    1.258_925_4
        * ((148840000.0 * freq_sq * freq_sq)
            / ((freq_sq + 424.36)
                * (freq_sq + 148840000.0)
                * ((freq_sq + 11599.29) * (freq_sq + 544496.41)).sqrt()))
}

/// Return the B-weighting curve value at a frequency.
pub fn get_equal_loudness_b_weight_for_frequency(freq: f32) -> f32 {
    let freq_sq = freq * freq;
    1.019_764_8
        * ((148840000.0 * freq * freq_sq)
            / ((freq_sq + 424.36) * (freq_sq + 148840000.0) * (freq_sq + 25122.25).sqrt()))
}

/// Return the C-weighting curve value at a frequency.
pub fn get_equal_loudness_c_weight_for_frequency(freq: f32) -> f32 {
    let freq_sq = freq * freq;
    1.006_931_7 * ((148840000.0 * freq_sq) / ((freq_sq + 424.36) * (freq_sq + 148840000.0)))
}

/// Return the D-weighting curve value at a frequency.
pub fn get_equal_loudness_d_weight_for_frequency(freq: f32) -> f32 {
    let freq_sq = freq * freq;
    let h1 = 1_037_918.5 - freq_sq;
    let h2 = 9837328.0 - freq_sq;
    let h = (h1 + 1_080_768.1 * freq_sq) / (h2 + 11723776.0 * freq_sq);
    (freq / 6.896_689e-5) * (h / ((freq_sq + 79919.29) * (freq_sq + 1345600.0))).sqrt()
}

/// Return the K-weighting curve value at a frequency.
pub fn get_equal_loudness_k_weight_for_frequency(freq: f32) -> f32 {
    const ORIGINAL_SAMPLE_RATE: f32 = 48000.0;
    const NYQUIST: f32 = ORIGINAL_SAMPLE_RATE / 2.0;
    if freq > NYQUIST || freq < 0.0 {
        return 0.0;
    }
    let normalized_frequency = freq / ORIGINAL_SAMPLE_RATE * 2.0 * PI;
    let pre_filter_power = {
        let numerator =
            calculate_polynomial(normalized_frequency, 1.535_124_9, -2.691_696_2, 1.198_392_9);
        let denominator =
            calculate_polynomial(normalized_frequency, 1.0, -1.690_659_3, 0.732_480_76);
        if denominator != 0.0 {
            numerator / denominator
        } else {
            0.0
        }
    };
    let rlb_filter_power = {
        let numerator = calculate_polynomial(normalized_frequency, 1.0, -2.0, 1.0);
        let denominator =
            calculate_polynomial(normalized_frequency, 1.0, -1.990_047_5, 0.990_072_25);
        if denominator != 0.0 {
            numerator / denominator
        } else {
            0.0
        }
    };
    (pre_filter_power * rlb_filter_power).abs().sqrt()
}

/// Return the unweighted (none) curve value.
pub fn get_equal_loudness_none_weight_for_frequency(_freq: f32) -> f32 {
    1.0
}

/// Evaluate the squared-magnitude polynomial used by K-weighting.
fn calculate_polynomial(freq: f32, x0: f32, x1: f32, x2: f32) -> f32 {
    let cos_freq = freq.cos();
    x1 * x1
        + (x0 - x2) * (x0 - x2)
        + 2.0 * x1 * (x0 + x2) * cos_freq
        + 4.0 * x0 * x2 * cos_freq * cos_freq
}

/// Mono perceptual loudness analyzer.
pub struct FLoudnessAnalyzer {
    settings: FLoudnessAnalyzerSettings,
    energy_scale: f32,
    min_freq_index: i32,
    max_freq_index: i32,
    fft: Option<Box<dyn IFFTAlgorithm>>,
    window: Vec<f32>,
    windowed_samples: Vec<f32>,
    complex_spectrum: Vec<f32>,
    real_spectrum: Vec<f32>,
    curve_weights: Vec<f32>,
}

impl FLoudnessAnalyzer {
    /// Create an analyzer with an optional injected FFT backend.
    pub fn with_fft(
        in_sample_rate: f32,
        in_settings: FLoudnessAnalyzerSettings,
        fft_algorithm: Option<Box<dyn IFFTAlgorithm>>,
    ) -> Self {
        assert!(
            (in_settings.fft_size as u32).is_power_of_two() && in_settings.fft_size >= 8,
            "FFT size must be a power of two of at least 8"
        );
        assert!(in_sample_rate > 0.0, "Sample rate must be positive");
        let mut settings = in_settings;
        let actual_fft_size = 1 << ceil_log2(settings.fft_size);
        let mut analyzer = Self {
            settings: settings.clone(),
            energy_scale: 1.0,
            min_freq_index: 0,
            max_freq_index: 0,
            fft: None,
            window: Vec::new(),
            windowed_samples: Vec::new(),
            complex_spectrum: Vec::new(),
            real_spectrum: Vec::new(),
            curve_weights: Vec::new(),
        };
        let Some(fft) = fft_algorithm else {
            return analyzer;
        };
        let other_window_size = settings.window_size;
        assert!(
            other_window_size <= actual_fft_size,
            "Window size must not exceed the actual FFT size"
        );
        if settings.window_size <= 0 {
            settings.window_size = actual_fft_size;
        }
        let window_size = settings.window_size as usize;
        let mut window = vec![1.0f32; window_size];
        let mut analysis_window = FWindow::new(settings.window_type, window_size, 1, false);
        analysis_window.apply_to_buffer(&mut window);
        let num_input_floats = fft.num_input_floats().max(0) as usize;
        let num_output_floats = fft.num_output_floats().max(0) as usize;
        let real_len = num_output_floats / 2;
        let freq_per_bin = in_sample_rate / num_output_floats as f32;
        let min_freq_index =
            round_half_from_zero(settings.min_analysis_frequency / freq_per_bin).max(0);
        let max_freq_index = (round_half_from_zero(settings.max_analysis_frequency / freq_per_bin)
            + 1)
        .min(real_len as i32);
        let mut curve_weights = vec![0.0f32; real_len];
        for (index, weight) in curve_weights.iter_mut().enumerate() {
            let freq = index as f32 * in_sample_rate / actual_fft_size as f32;
            let weighting = analyzer.get_equal_loudness_weight_for_frequency(freq);
            *weight = weighting * weighting;
        }
        analyzer.settings = settings;
        analyzer.fft = Some(fft);
        analyzer.window = window;
        analyzer.windowed_samples = vec![0.0; num_input_floats];
        analyzer.complex_spectrum = vec![0.0; num_output_floats];
        analyzer.real_spectrum = vec![0.0; real_len];
        analyzer.min_freq_index = min_freq_index;
        analyzer.max_freq_index = max_freq_index;
        analyzer.curve_weights = curve_weights;
        analyzer.energy_scale = analyzer.calculate_energy_scaling();
        analyzer
    }

    /// Create an analyzer using the default FFT factory.
    pub fn new(in_sample_rate: f32, in_settings: FLoudnessAnalyzerSettings) -> Self {
        let fft = FFFTFactory::new_fft_for_log2_size(ceil_log2(in_settings.fft_size));
        Self::with_fft(in_sample_rate, in_settings, fft)
    }

    /// Return the analyzer settings.
    pub fn get_settings(&self) -> &FLoudnessAnalyzerSettings {
        &self.settings
    }

    /// Calculate the perceptual energy of one window of mono audio.
    pub fn calculate_perceptual_energy(&mut self, in_view: &[f32]) -> f32 {
        assert_eq!(
            in_view.len(),
            self.window.len(),
            "Input window length mismatch"
        );
        let mut total = 0.0f32;
        let Some(fft) = self.fft.as_mut() else {
            return 0.0;
        };
        for ((destination, input), window) in self
            .windowed_samples
            .iter_mut()
            .zip(in_view.iter())
            .zip(self.window.iter())
        {
            *destination = *input * *window;
        }
        fft.forward_real_to_complex(&self.windowed_samples, &mut self.complex_spectrum);
        for (index, real) in self.real_spectrum.iter_mut().enumerate() {
            let real_value = self.complex_spectrum.get(2 * index).copied().unwrap_or(0.0);
            let imag_value = self
                .complex_spectrum
                .get(2 * index + 1)
                .copied()
                .unwrap_or(0.0);
            *real = real_value * real_value + imag_value * imag_value;
        }
        for index in self.min_freq_index..self.max_freq_index {
            let spectrum = self
                .real_spectrum
                .get(index as usize)
                .copied()
                .unwrap_or(0.0);
            let weight = self
                .curve_weights
                .get(index as usize)
                .copied()
                .unwrap_or(0.0);
            total += spectrum * weight;
        }
        total * self.energy_scale
    }

    /// Calculate loudness in decibels for one window of mono audio.
    pub fn calculate_loudness(&mut self, in_view: &[f32]) -> f32 {
        Self::convert_perceptual_energy_to_loudness(self.calculate_perceptual_energy(in_view))
    }

    /// Convert perceptual energy to loudness in decibels.
    pub fn convert_perceptual_energy_to_loudness(in_perceptual_energy: f32) -> f32 {
        10.0 * in_perceptual_energy.ln() / 10.0f32.ln()
    }

    /// Convert perceptual energy to LKFS.
    pub fn convert_perceptual_energy_to_lkfs(in_perceptual_energy: f32) -> f32 {
        10.0 * in_perceptual_energy.ln() / 10.0f32.ln() - 0.691
    }

    /// Return the equal loudness weight for a frequency.
    pub fn get_equal_loudness_weight_for_frequency(&self, in_hz: f32) -> f32 {
        match self.settings.loudness_curve_type {
            ELoudnessCurveType::A => get_equal_loudness_a_weight_for_frequency(in_hz),
            ELoudnessCurveType::B => get_equal_loudness_b_weight_for_frequency(in_hz),
            ELoudnessCurveType::C => get_equal_loudness_c_weight_for_frequency(in_hz),
            ELoudnessCurveType::D => get_equal_loudness_d_weight_for_frequency(in_hz),
            ELoudnessCurveType::K => get_equal_loudness_k_weight_for_frequency(in_hz),
            ELoudnessCurveType::None => get_equal_loudness_none_weight_for_frequency(in_hz),
        }
    }

    /// Calculate the energy scale for the configured normalization method.
    fn calculate_energy_scaling(&self) -> f32 {
        match self.settings.scaling_method {
            ELoudnessAnalyzerScalingMethod::BackCompatible => {
                self.calculate_energy_scaling_back_compatible()
            }
            ELoudnessAnalyzerScalingMethod::Corrected => self.calculate_energy_scaling_corrected(),
        }
    }

    /// Calculate the legacy energy scale.
    fn calculate_energy_scaling_back_compatible(&self) -> f32 {
        let Some(fft) = self.fft.as_ref() else {
            return 1.0;
        };
        let fft_scaling =
            get_power_spectrum_scaling(fft.size(), fft.forward_scaling(), EFFTScaling::None);
        let size_scaling = 1.0 / self.settings.fft_size as f32;
        let curve_at_1khz = self.get_equal_loudness_weight_for_frequency(1000.0);
        let mut curve_scaling = 1.0;
        if curve_at_1khz > 0.0 {
            curve_scaling = 1.0 / curve_at_1khz;
            curve_scaling *= curve_scaling;
        }
        fft_scaling * size_scaling * curve_scaling
    }

    /// Calculate the window-normalized energy scale.
    fn calculate_energy_scaling_corrected(&self) -> f32 {
        let Some(fft) = self.fft.as_ref() else {
            return 1.0;
        };
        let fft_scaling =
            get_power_spectrum_scaling(fft.size(), fft.forward_scaling(), EFFTScaling::None);
        let window_scaling = self.calculate_window_energy_scaling();
        2.0 * fft_scaling * window_scaling
    }

    /// Calculate the reciprocal energy of the analysis window.
    fn calculate_window_energy_scaling(&self) -> f32 {
        let window_energy: f32 = self.window.iter().map(|value| value * value).sum();
        if window_energy == 0.0 {
            1.0
        } else {
            1.0 / window_energy
        }
    }
}

/// Multichannel perceptual loudness analyzer.
pub struct FMultichannelLoudnessAnalyzer {
    analyzer: FLoudnessAnalyzer,
    mono_buffer: Vec<f32>,
    requested_channel_weights: Vec<f32>,
    channel_weights: Vec<f32>,
}

impl FMultichannelLoudnessAnalyzer {
    /// Create a multichannel analyzer with an optional injected FFT backend.
    pub fn with_fft(
        in_sample_rate: f32,
        in_settings: FLoudnessAnalyzerSettings,
        fft_algorithm: Option<Box<dyn IFFTAlgorithm>>,
    ) -> Self {
        let analyzer = FLoudnessAnalyzer::with_fft(in_sample_rate, in_settings, fft_algorithm);
        let window_size = analyzer.get_settings().window_size.max(0) as usize;
        Self {
            analyzer,
            mono_buffer: vec![0.0; window_size],
            requested_channel_weights: Vec::new(),
            channel_weights: Vec::new(),
        }
    }

    /// Create a multichannel analyzer using the default FFT factory.
    pub fn new(in_sample_rate: f32, in_settings: FLoudnessAnalyzerSettings) -> Self {
        let fft = FFFTFactory::new_fft_for_log2_size(ceil_log2(in_settings.fft_size));
        Self::with_fft(in_sample_rate, in_settings, fft)
    }

    /// Return the analyzer settings.
    pub fn get_settings(&self) -> &FLoudnessAnalyzerSettings {
        self.analyzer.get_settings()
    }

    /// Calculate channel energies and the weighted overall energy.
    pub fn calculate_perceptual_energy(
        &mut self,
        in_view: &[f32],
        in_num_channels: i32,
        out_channel_energies: &mut [f32],
    ) -> f32 {
        let window_size = self.analyzer.get_settings().window_size.max(0) as usize;
        assert_eq!(
            in_view.len(),
            window_size * in_num_channels.max(0) as usize,
            "Input length does not match channel count and window size"
        );
        assert_eq!(
            out_channel_energies.len(),
            in_num_channels.max(0) as usize,
            "Output channel energy length mismatch"
        );
        if self.channel_weights.len() != in_num_channels as usize {
            self.initialize_channel_weights(in_num_channels);
        }
        let mut energy = 0.0f32;
        for channel in 0..in_num_channels.max(0) as usize {
            for frame in 0..window_size {
                self.mono_buffer[frame] = in_view[frame * in_num_channels as usize + channel];
            }
            let channel_energy = self.analyzer.calculate_perceptual_energy(&self.mono_buffer);
            out_channel_energies[channel] = channel_energy;
            energy += self.channel_weights.get(channel).copied().unwrap_or(1.0) * channel_energy;
        }
        energy
    }

    /// Calculate channel loudness and the weighted overall loudness.
    pub fn calculate_loudness(
        &mut self,
        in_view: &[f32],
        in_num_channels: i32,
        out_channel_loudness: &mut [f32],
    ) -> f32 {
        let energy =
            self.calculate_perceptual_energy(in_view, in_num_channels, out_channel_loudness);
        for value in out_channel_loudness.iter_mut() {
            *value = FLoudnessAnalyzer::convert_perceptual_energy_to_loudness(*value);
        }
        FLoudnessAnalyzer::convert_perceptual_energy_to_loudness(energy)
    }

    /// Request custom per-channel weights for future analyses.
    pub fn set_channel_weights(&mut self, in_channel_weights: &[f32]) {
        self.requested_channel_weights = in_channel_weights.to_vec();
        self.channel_weights.clear();
    }

    /// Build the channel weight vector for a channel count.
    fn initialize_channel_weights(&mut self, in_num_channels: i32) {
        let count = in_num_channels.max(0) as usize;
        if self.requested_channel_weights.len() == count {
            self.channel_weights = self.requested_channel_weights.clone();
            return;
        }
        self.channel_weights.resize(count, 1.0);
        for (channel, weight) in self.channel_weights.iter_mut().enumerate() {
            *weight = audio_channel_utils::get_channel_type_at_index(channel as i32)
                .map(audio_channel_utils::get_channel_weight)
                .unwrap_or(1.0);
        }
    }
}

/// Round to the nearest integer with halves rounded away from zero.
fn round_half_from_zero(value: f32) -> i32 {
    if value >= 0.0 {
        (value + 0.5).floor() as i32
    } else {
        (value - 0.5).ceil() as i32
    }
}
