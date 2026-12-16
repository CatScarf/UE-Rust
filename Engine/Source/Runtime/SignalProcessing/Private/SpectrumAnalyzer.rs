use crate::audio_fft::{EWindowType, FWindow, ceil_log2, get_cola_hop_size_for_window};
use crate::circular_audio_buffer::TCircularAudioBuffer;
use crate::fft_algorithm::{EFFTScaling, FFFTFactory, IFFTAlgorithm};

/// Peak interpolation modes for frequency sampling.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EPeakInterpolationMethod {
    NearestNeighbor,
    #[default]
    Linear,
    Quadratic,
}

/// Settings for a rolling spectrum analyzer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FSpectrumAnalyzerSettings {
    pub window_type: EWindowType,
    pub fft_size: i32,
    pub hop_size: f32,
}

impl Default for FSpectrumAnalyzerSettings {
    /// Create the engine default spectrum analyzer settings.
    fn default() -> Self {
        Self {
            window_type: EWindowType::Hann,
            fft_size: 512,
            hop_size: 0.0,
        }
    }
}

/// Spectrum band extractor metric.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ESpectrumMetric {
    Magnitude,
    Power,
    #[default]
    Decibel,
}

/// Settings for a spectrum band extractor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FSpectrumBandExtractorSettings {
    pub metric: ESpectrumMetric,
    pub decibel_noise_floor: f32,
    pub b_do_normalize: bool,
    pub b_do_auto_range: bool,
    pub auto_range_release_time_in_seconds: f32,
    pub auto_range_attack_time_in_seconds: f32,
}

impl Default for FSpectrumBandExtractorSettings {
    /// Create the engine default band extractor settings.
    fn default() -> Self {
        Self {
            metric: ESpectrumMetric::Decibel,
            decibel_noise_floor: -40.0,
            b_do_normalize: true,
            b_do_auto_range: true,
            auto_range_release_time_in_seconds: 30.0,
            auto_range_attack_time_in_seconds: 1.0,
        }
    }
}

/// Spectrum description supplied to a band extractor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FSpectrumBandExtractorSpectrumSettings {
    pub sample_rate: f32,
    pub fft_size: i32,
    pub fft_scaling: EFFTScaling,
    pub window_type: EWindowType,
}

/// Band extraction interpolation method.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EBandType {
    NearestNeighbor,
    Lerp,
    Quadratic,
    #[default]
    ConstantQ,
}

/// Settings for one extracted band.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FBandSettings {
    pub band_type: EBandType,
    pub center_frequency: f32,
    pub q_factor: f32,
}

impl Default for FBandSettings {
    /// Create the default constant-Q band settings.
    fn default() -> Self {
        Self {
            band_type: EBandType::ConstantQ,
            center_frequency: 0.0,
            q_factor: 10.0,
        }
    }
}

/// Interface for spectrum band extractors.
pub trait ISpectrumBandExtractor {
    /// Update metric and normalization settings.
    fn set_settings(&mut self, in_settings: FSpectrumBandExtractorSettings);

    /// Update the spectrum description used to rebuild band specs.
    fn set_spectrum_settings(&mut self, in_settings: FSpectrumBandExtractorSpectrumSettings);

    /// Remove all bands.
    fn remove_all_bands(&mut self);

    /// Return the number of configured bands.
    fn get_num_bands(&self) -> i32;

    /// Add a band.
    fn add_band(&mut self, in_settings: FBandSettings);

    /// Extract band values from a complex spectrum.
    fn extract_bands(
        &mut self,
        in_complex_buffer: &[f32],
        in_timestamp: f64,
        out_values: &mut Vec<f32>,
    );
}

/// Band specification with resolved FFT indices and weights.
#[derive(Clone, Debug)]
struct FBandSpec {
    out_index: i32,
    power_spectrum_scale: f32,
    settings: FBandSettings,
    data: FBandSpecData,
}

#[derive(Clone, Debug)]
enum FBandSpecData {
    NearestNeighbor {
        index: i32,
    },
    Lerp {
        lower_index: i32,
        upper_index: i32,
        alpha: f32,
    },
    Quadratic {
        lower_index: i32,
        mid_index: i32,
        upper_index: i32,
        lower_weight: f32,
        mid_weight: f32,
        upper_weight: f32,
    },
    ConstantQ {
        start_index: i32,
        weights: Vec<f32>,
        work_buffer: Vec<f32>,
    },
}

/// Minimum/maximum tracker with attack and release time constants.
#[derive(Clone, Debug)]
struct FAutoRange {
    current_minimum: f32,
    current_maximum: f32,
    attack_time_constant: f32,
    release_time_constant: f32,
    b_are_current_values_valid: bool,
}

impl FAutoRange {
    /// Create an auto-range tracker with the supplied windows.
    fn new(in_attack_time: f32, in_release_time: f32) -> Self {
        let mut range = Self {
            current_minimum: 0.0,
            current_maximum: 0.0,
            attack_time_constant: 1.0,
            release_time_constant: 1.0,
            b_are_current_values_valid: false,
        };
        range.set_attack_time(in_attack_time);
        range.set_release_time(in_release_time);
        range
    }

    /// Set the range directly.
    fn set(&mut self, in_minimum: f32, in_maximum: f32) {
        self.current_minimum = in_minimum;
        self.current_maximum = in_maximum;
        self.b_are_current_values_valid = true;
    }

    /// Update the tracked range toward the observed minimum and maximum.
    fn update(&mut self, in_minimum_value: f32, in_maximum_value: f32, in_time_delta: f32) {
        if self.b_are_current_values_valid {
            let delta = in_time_delta.max(0.0);
            let attack = delta * self.attack_time_constant;
            let release = delta * self.release_time_constant;
            let max_diff = in_maximum_value - self.current_maximum;
            if max_diff > 0.0 {
                self.current_maximum += max_diff * attack;
            } else {
                self.current_maximum += max_diff * release;
            }
            let min_diff = in_minimum_value - self.current_minimum;
            if min_diff < 0.0 {
                self.current_minimum += min_diff * attack;
            } else {
                self.current_minimum += min_diff * release;
            }
        } else {
            self.set(in_minimum_value, in_maximum_value);
        }
    }

    /// Normalize values into the tracked minimum/maximum range.
    fn normalize(&self, values: &mut [f32]) {
        for value in values.iter_mut() {
            *value = value.clamp(self.current_minimum, self.current_maximum);
            *value -= self.current_minimum;
        }
        let range = (self.current_maximum - self.current_minimum).max(1.0e-8);
        for value in values.iter_mut() {
            *value /= range;
        }
    }

    /// Set the attack time.
    fn set_attack_time(&mut self, in_attack_time: f32) {
        self.attack_time_constant = 0.9 / in_attack_time.max(0.001);
    }

    /// Set the release time.
    fn set_release_time(&mut self, in_release_time: f32) {
        self.release_time_constant = 0.9 / in_release_time.max(0.001);
    }
}

/// Concrete spectrum band extractor.
pub struct FSpectrumBandExtractor {
    settings: FSpectrumBandExtractorSettings,
    spectrum_settings: FSpectrumBandExtractorSpectrumSettings,
    last_timestamp: f64,
    power_spectrum: Vec<f32>,
    band_specs: Vec<FBandSpec>,
    auto_range: FAutoRange,
}

impl FSpectrumBandExtractor {
    /// Create a band extractor with metric and normalization settings.
    pub fn new(in_settings: FSpectrumBandExtractorSettings) -> Self {
        Self {
            settings: in_settings,
            spectrum_settings: FSpectrumBandExtractorSpectrumSettings::default(),
            last_timestamp: 0.0,
            power_spectrum: Vec::new(),
            band_specs: Vec::new(),
            auto_range: FAutoRange::new(
                in_settings.auto_range_attack_time_in_seconds,
                in_settings.auto_range_release_time_in_seconds,
            ),
        }
    }

    /// Resolve one band specification against current settings.
    fn resolve_spec(&self, out_index: i32, in_settings: FBandSettings) -> FBandSpec {
        let power_spectrum_scale = power_spectrum_scale(
            self.spectrum_settings.fft_size,
            self.spectrum_settings.fft_scaling,
        );
        let max_spectrum_index = self.spectrum_settings.fft_size / 2;
        let position = in_settings.center_frequency / self.spectrum_settings.sample_rate.max(1.0)
            * self.spectrum_settings.fft_size as f32;
        let data = match in_settings.band_type {
            EBandType::NearestNeighbor => FBandSpecData::NearestNeighbor {
                index: (position.round() as i32).clamp(0, max_spectrum_index),
            },
            EBandType::Lerp => {
                let lower = (position.floor() as i32).clamp(0, max_spectrum_index);
                let upper = (lower + 1).clamp(0, max_spectrum_index);
                FBandSpecData::Lerp {
                    lower_index: lower,
                    upper_index: upper,
                    alpha: (position - position.floor()).clamp(0.0, 1.0),
                }
            }
            EBandType::Quadratic => {
                let mid = (position.round() as i32).clamp(0, max_spectrum_index);
                let lower = (mid - 1).clamp(0, max_spectrum_index);
                let upper = (mid + 1).clamp(0, max_spectrum_index);
                let relative = position - lower as f32;
                FBandSpecData::Quadratic {
                    lower_index: lower,
                    mid_index: mid,
                    upper_index: upper,
                    lower_weight: (relative - 1.0) * (relative - 2.0) / 2.0,
                    mid_weight: -(relative * (relative - 2.0)),
                    upper_weight: relative * (relative - 1.0) / 2.0,
                }
            }
            EBandType::ConstantQ => {
                use crate::constant_q::EPseudoConstantQNormalization;
                use crate::constant_q::FPseudoConstantQ;
                use crate::constant_q::FPseudoConstantQBandSettings;
                let band_settings = FPseudoConstantQBandSettings {
                    center_freq: in_settings.center_frequency,
                    band_width: in_settings.center_frequency.max(1.0e-8)
                        / in_settings.q_factor.max(1.0e-8),
                    fft_size: self.spectrum_settings.fft_size,
                    sample_rate: self.spectrum_settings.sample_rate.max(1.0),
                    normalization: EPseudoConstantQNormalization::EqualEnergy,
                };
                let mut weights = Vec::new();
                let mut start_index = 0;
                FPseudoConstantQ::fill_array_with_constant_q_band(
                    &band_settings,
                    &mut weights,
                    &mut start_index,
                );
                let work_buffer = vec![0.0; weights.len()];
                FBandSpecData::ConstantQ {
                    start_index,
                    weights,
                    work_buffer,
                }
            }
        };
        FBandSpec {
            out_index,
            power_spectrum_scale,
            settings: in_settings,
            data,
        }
    }

    /// Extract one band value from the power spectrum.
    fn extract_one(spec: &mut FBandSpec, input: &[f32]) -> f32 {
        let value = match &mut spec.data {
            FBandSpecData::NearestNeighbor { index } => input
                .get((*index).clamp(0, input.len() as i32) as usize)
                .copied()
                .unwrap_or(0.0),
            FBandSpecData::Lerp {
                lower_index,
                upper_index,
                alpha,
            } => {
                let lower = input
                    .get((*lower_index).clamp(0, input.len() as i32) as usize)
                    .copied()
                    .unwrap_or(0.0);
                let upper = input
                    .get((*upper_index).clamp(0, input.len() as i32) as usize)
                    .copied()
                    .unwrap_or(0.0);
                lower + (upper - lower) * *alpha
            }
            FBandSpecData::Quadratic {
                lower_index,
                mid_index,
                upper_index,
                lower_weight,
                mid_weight,
                upper_weight,
            } => {
                let lower = input
                    .get((*lower_index).clamp(0, input.len() as i32) as usize)
                    .copied()
                    .unwrap_or(0.0);
                let mid = input
                    .get((*mid_index).clamp(0, input.len() as i32) as usize)
                    .copied()
                    .unwrap_or(0.0);
                let upper = input
                    .get((*upper_index).clamp(0, input.len() as i32) as usize)
                    .copied()
                    .unwrap_or(0.0);
                lower * *lower_weight + mid * *mid_weight + upper * *upper_weight
            }
            FBandSpecData::ConstantQ {
                start_index,
                weights,
                work_buffer,
            } => {
                let safe_start = (*start_index).clamp(0, input.len() as i32) as usize;
                if safe_start + weights.len() > input.len() {
                    0.0
                } else {
                    work_buffer.copy_from_slice(&input[safe_start..safe_start + weights.len()]);
                    work_buffer
                        .iter()
                        .zip(weights.iter())
                        .map(|(value, weight)| value * weight)
                        .sum()
                }
            }
        };
        value * spec.power_spectrum_scale
    }

    /// Apply the configured metric to normalized band values.
    fn apply_metric(&self, values: &mut [f32]) {
        match self.settings.metric {
            ESpectrumMetric::Magnitude => {
                for value in values.iter_mut() {
                    *value = value.max(0.0).sqrt();
                }
            }
            ESpectrumMetric::Decibel => {
                for value in values.iter_mut() {
                    *value = 10.0 * value.max(1.0e-12).log10();
                }
            }
            ESpectrumMetric::Power => {}
        }
    }

    /// Normalize decibel values into the zero-to-one range.
    fn normalize_decibels(&self, values: &mut [f32]) {
        if self.settings.metric == ESpectrumMetric::Decibel {
            for value in values.iter_mut() {
                if !value.is_finite() {
                    *value = self.settings.decibel_noise_floor;
                }
                *value = value.max(self.settings.decibel_noise_floor)
                    - self.settings.decibel_noise_floor;
            }
            let range = (-self.settings.decibel_noise_floor).max(0.01);
            for value in values.iter_mut() {
                *value /= range;
            }
        }
    }
}

impl ISpectrumBandExtractor for FSpectrumBandExtractor {
    /// Update metric and autorange settings.
    fn set_settings(&mut self, in_settings: FSpectrumBandExtractorSettings) {
        self.settings = in_settings;
        self.auto_range
            .set_attack_time(in_settings.auto_range_attack_time_in_seconds);
        self.auto_range
            .set_release_time(in_settings.auto_range_release_time_in_seconds);
    }

    /// Rebuild every band spec when the spectrum description changes.
    fn set_spectrum_settings(&mut self, in_settings: FSpectrumBandExtractorSpectrumSettings) {
        let changed = self.spectrum_settings != in_settings;
        self.spectrum_settings = in_settings;
        if changed {
            for index in 0..self.band_specs.len() {
                let out_index = self.band_specs[index].out_index;
                let settings = self.band_specs[index].settings;
                let spec = self.resolve_spec(out_index, settings);
                self.band_specs[index] = spec;
            }
        }
    }

    /// Remove all configured bands.
    fn remove_all_bands(&mut self) {
        self.band_specs.clear();
    }

    /// Return the number of configured bands.
    fn get_num_bands(&self) -> i32 {
        self.band_specs.len() as i32
    }

    /// Add one band using the current spectrum settings.
    fn add_band(&mut self, in_settings: FBandSettings) {
        let out_index = self.get_num_bands();
        let spec = self.resolve_spec(out_index, in_settings);
        self.band_specs.push(spec);
    }

    /// Extract band values from a complex spectrum.
    fn extract_bands(
        &mut self,
        in_complex_buffer: &[f32],
        in_timestamp: f64,
        out_values: &mut Vec<f32>,
    ) {
        let time_delta = (in_timestamp - self.last_timestamp).max(0.0) as f32;
        self.last_timestamp = in_timestamp;
        assert_eq!(
            in_complex_buffer.len(),
            (self.spectrum_settings.fft_size + 2).max(0) as usize,
            "Complex buffer does not match FFT size"
        );
        out_values.clear();
        out_values.resize(self.get_num_bands().max(0) as usize, 0.0);
        let num_complex = in_complex_buffer.len();
        self.power_spectrum = vec![0.0; num_complex / 2];
        for (power, complex) in self
            .power_spectrum
            .iter_mut()
            .zip(in_complex_buffer.as_chunks::<2>().0.iter())
        {
            *power = complex[0] * complex[0] + complex[1] * complex[1];
        }
        for spec in &mut self.band_specs {
            let value = Self::extract_one(spec, &self.power_spectrum);
            if (spec.out_index as usize) < out_values.len() {
                out_values[spec.out_index as usize] = value;
            }
        }
        self.apply_metric(out_values);
        if self.settings.b_do_auto_range {
            self.normalize_decibels(out_values);
            let minimum = out_values.iter().copied().fold(f32::MAX, f32::min);
            let maximum = out_values.iter().copied().fold(f32::MIN, f32::max);
            self.auto_range.update(minimum, maximum, time_delta);
            self.auto_range.normalize(out_values);
        } else if self.settings.b_do_normalize {
            self.normalize_decibels(out_values);
            for value in out_values.iter_mut() {
                *value = value.clamp(0.0, 1.0);
            }
        }
    }
}

/// Power scaling for the FFT scaling convention.
fn power_spectrum_scale(fft_size: i32, scaling: EFFTScaling) -> f32 {
    let size = fft_size.max(1) as f32;
    match scaling {
        EFFTScaling::MultipliedByFFTSize => 1.0 / (size * size),
        EFFTScaling::MultipliedBySqrtFFTSize => 1.0 / size,
        EFFTScaling::DividedByFFTSize => size * size,
        EFFTScaling::DividedBySqrtFFTSize => size,
        EFFTScaling::None => 1.0,
    }
}

impl Default for FSpectrumBandExtractorSpectrumSettings {
    /// Create the engine default extractor spectrum settings.
    fn default() -> Self {
        Self {
            sample_rate: 48000.0,
            fft_size: 1024,
            fft_scaling: EFFTScaling::None,
            window_type: EWindowType::None,
        }
    }
}

/// Triple-buffered frequency-domain analysis output.
#[derive(Clone, Debug)]
pub struct FSpectrumAnalyzerBuffer {
    complex_buffers: Vec<Vec<f32>>,
    timestamps: Vec<f64>,
    output_index: usize,
    input_index: usize,
}

impl Default for FSpectrumAnalyzerBuffer {
    /// Create the default four-buffer frequency store.
    fn default() -> Self {
        Self {
            complex_buffers: Vec::new(),
            timestamps: vec![0.0; 4],
            output_index: 0,
            input_index: 0,
        }
    }
}

impl FSpectrumAnalyzerBuffer {
    /// Create a frequency buffer set sized for an FFT output.
    pub fn new(in_num: i32) -> Self {
        let mut buffer = Self::default();
        buffer.reset(in_num);
        buffer
    }

    /// Reset all four buffers and indices.
    pub fn reset(&mut self, in_num: i32) {
        const SPECTRUM_ANALYZER_BUFFER_SIZE: usize = 4;
        self.complex_buffers =
            vec![vec![0.0; in_num.max(0) as usize]; SPECTRUM_ANALYZER_BUFFER_SIZE];
        self.timestamps = vec![0.0; SPECTRUM_ANALYZER_BUFFER_SIZE];
        self.input_index = 0;
        self.output_index = 0;
    }

    /// Advance the input index without colliding with the output index.
    fn increment_input_index(&mut self) {
        self.input_index = (self.input_index + 1) % self.complex_buffers.len();
        if self.input_index == self.output_index {
            self.input_index = (self.input_index + 1) % self.complex_buffers.len();
        }
    }

    /// Advance the output index without colliding with the input index.
    fn increment_output_index(&mut self) {
        self.output_index = (self.output_index + 1) % self.complex_buffers.len();
        if self.input_index == self.output_index {
            self.output_index = (self.output_index + 1) % self.complex_buffers.len();
        }
    }

    /// Return the current writable complex buffer.
    pub fn start_work_on_buffer(&mut self) -> &mut Vec<f32> {
        &mut self.complex_buffers[self.input_index]
    }

    /// Store the output timestamp and publish the writable buffer.
    pub fn stop_work_on_buffer(&mut self, in_timestamp: f64) {
        self.timestamps[self.input_index] = in_timestamp;
        self.increment_input_index();
    }

    /// Return the most recent complex buffer and timestamp.
    pub fn lock_most_recent_buffer(&mut self) -> (&[f32], f64) {
        (
            self.complex_buffers[self.output_index].as_slice(),
            self.timestamps[self.output_index],
        )
    }

    /// Advance to the next published output buffer.
    pub fn unlock_buffer(&mut self) {
        self.increment_output_index();
    }
}

/// Rolling spectrum analyzer.
pub struct FSpectrumAnalyzer {
    current_settings: FSpectrumAnalyzerSettings,
    b_settings_were_updated: bool,
    b_is_initialized: bool,
    sample_rate: f32,
    window: FWindow,
    fft_size: i32,
    hop_in_samples: i32,
    fft_scaling: EFFTScaling,
    analysis_time_domain_buffer: Vec<f32>,
    sample_counter: i64,
    input_queue: TCircularAudioBuffer<f32>,
    frequency_buffer: FSpectrumAnalyzerBuffer,
    locked_buffer_timestamp: f64,
    locked_frequency_vector: Option<Vec<f32>>,
    fft: Option<Box<dyn IFFTAlgorithm>>,
    b_use_factory_fft: bool,
}

impl Default for FSpectrumAnalyzer {
    /// Create an uninitialized analyzer with default settings.
    fn default() -> Self {
        Self {
            current_settings: FSpectrumAnalyzerSettings::default(),
            b_settings_were_updated: false,
            b_is_initialized: false,
            sample_rate: 0.0,
            window: FWindow::new(EWindowType::Hann, 512, 1, false),
            fft_size: 0,
            hop_in_samples: 0,
            fft_scaling: EFFTScaling::None,
            analysis_time_domain_buffer: Vec::new(),
            sample_counter: 0,
            input_queue: TCircularAudioBuffer::new(4096),
            frequency_buffer: FSpectrumAnalyzerBuffer::default(),
            locked_buffer_timestamp: 0.0,
            locked_frequency_vector: None,
            fft: None,
            b_use_factory_fft: true,
        }
    }
}

impl FSpectrumAnalyzer {
    /// Create an analyzer with settings, sample rate and an optional FFT backend.
    pub fn with_fft(
        in_settings: FSpectrumAnalyzerSettings,
        in_sample_rate: f32,
        fft_algorithm: Option<Box<dyn IFFTAlgorithm>>,
    ) -> Self {
        let b_use_factory_fft = fft_algorithm.is_none();
        let mut analyzer = Self {
            current_settings: in_settings,
            sample_rate: in_sample_rate,
            fft: fft_algorithm,
            b_use_factory_fft,
            ..Self::default()
        };
        analyzer.reset_settings();
        analyzer.b_is_initialized = true;
        analyzer
    }

    /// Create an initialized analyzer using the default FFT factory.
    pub fn new(in_settings: FSpectrumAnalyzerSettings, in_sample_rate: f32) -> Self {
        Self::with_fft(in_settings, in_sample_rate, None)
    }

    /// Initialize the analyzer with default settings.
    pub fn init_default(&mut self, in_sample_rate: f32) {
        self.init(FSpectrumAnalyzerSettings::default(), in_sample_rate);
    }

    /// Initialize the analyzer settings and input queue capacity.
    pub fn init(&mut self, in_settings: FSpectrumAnalyzerSettings, in_sample_rate: f32) {
        self.current_settings = in_settings;
        self.b_settings_were_updated = false;
        self.sample_rate = in_sample_rate;
        self.sample_counter = 0;
        self.input_queue
            .set_capacity((self.current_settings.fft_size * 4).max(4096) as u32);
        self.frequency_buffer.reset(self.current_settings.fft_size);
        self.reset_settings();
        self.b_is_initialized = true;
    }

    /// Rebuild window, FFT and buffers from current settings.
    fn reset_settings(&mut self) {
        if self.locked_frequency_vector.is_some() {
            return;
        }
        let fft_size = self.current_settings.fft_size.max(1) as usize;
        self.window = FWindow::new(self.current_settings.window_type, fft_size, 1, false);
        self.fft_size = self.current_settings.fft_size;
        self.hop_in_samples = if self.current_settings.hop_size.abs() < 1.0e-8 {
            get_cola_hop_size_for_window(self.current_settings.window_type, self.fft_size as u32)
                as i32
        } else {
            (self.fft_size as f32 * self.current_settings.hop_size).floor() as i32
        };
        if self.b_use_factory_fft || self.fft.is_none() {
            self.fft = FFFTFactory::new_fft_for_log2_size(ceil_log2(self.fft_size));
        }
        if let Some(fft) = self.fft.as_ref() {
            self.fft_scaling = fft.forward_scaling();
            let num_input = fft.num_input_floats().max(0) as usize;
            self.analysis_time_domain_buffer = vec![0.0; num_input];
            let num_output = fft.num_output_floats().max(0) as usize;
            self.frequency_buffer.reset(num_output as i32);
        } else {
            self.fft_scaling = EFFTScaling::None;
            self.analysis_time_domain_buffer = vec![0.0; self.fft_size.max(0) as usize];
            self.frequency_buffer.reset(self.fft_size);
        }
        self.b_settings_were_updated = false;
    }

    /// Update the analyzer settings for the next analysis.
    pub fn set_settings(&mut self, in_settings: FSpectrumAnalyzerSettings) {
        self.current_settings = in_settings;
        self.b_settings_were_updated = true;
    }

    /// Return the current analyzer settings.
    pub fn get_settings(&self) -> FSpectrumAnalyzerSettings {
        self.current_settings
    }

    /// Return whether the analyzer has been initialized.
    pub fn is_initialized(&self) -> bool {
        self.b_is_initialized
    }

    /// Push mono audio into the analyzer input queue.
    pub fn push_audio(&mut self, in_buffer: &[f32], num_samples: i32) -> bool {
        self.sample_counter += num_samples as i64;
        self.input_queue
            .push_slice(&in_buffer[..num_samples.max(0) as usize])
            == num_samples.max(0) as usize
    }

    /// Interpolate complex frequency data at the requested frequency.
    fn perform_interpolation(
        &self,
        in_complex_buffer: &[f32],
        in_method: EPeakInterpolationMethod,
        in_freq: f32,
    ) -> (f32, f32) {
        let vector_length = in_complex_buffer.len() as i32;
        let nyquist_position = vector_length - 2;
        let nyquist = self.sample_rate / 2.0;
        let normalized_freq = in_freq / nyquist;
        let position = if in_freq >= 0.0 {
            normalized_freq * vector_length as f32
        } else {
            0.0
        };
        match in_method {
            EPeakInterpolationMethod::NearestNeighbor => {
                let index = ((position.round() as i32) & !1).clamp(0, nyquist_position);
                (
                    in_complex_buffer[index as usize],
                    in_complex_buffer[(index + 1) as usize],
                )
            }
            EPeakInterpolationMethod::Linear => {
                let lower_index = ((position.floor() as i32) & !1).clamp(0, nyquist_position);
                let upper_index = (lower_index + 2).clamp(0, nyquist_position);
                let fraction = position - lower_index as f32;
                let y1_real = in_complex_buffer[lower_index as usize];
                let real = y1_real;
                let y1_imag = in_complex_buffer[(lower_index + 1) as usize];
                let y2_imag = in_complex_buffer[(upper_index + 1) as usize];
                let imag = y1_imag + (y2_imag - y1_imag) * fraction;
                (real, imag)
            }
            EPeakInterpolationMethod::Quadratic => {
                let mid_index = ((position.round() as i32) & !1).clamp(0, nyquist_position);
                let lower_index = (mid_index - 2).max(0);
                let upper_index = (mid_index + 2).min(nyquist_position);
                let y1_real = in_complex_buffer[lower_index as usize];
                let y2_real = in_complex_buffer[mid_index as usize];
                let y3_real = in_complex_buffer[upper_index as usize];
                let interp_real = (y3_real - y1_real) / (2.0 * (2.0 * y2_real - y1_real - y3_real));
                let y1_imag = in_complex_buffer[(lower_index + 1) as usize];
                let y2_imag = in_complex_buffer[(mid_index + 1) as usize];
                let y3_imag = in_complex_buffer[(upper_index + 1) as usize];
                let interp_imag = (y3_imag - y1_imag) / (2.0 * (2.0 * y2_imag - y1_imag - y3_imag));
                (interp_real, interp_imag)
            }
        }
    }

    /// Return the complex vector to sample for a query.
    fn get_query_buffer(&mut self) -> Vec<f32> {
        if let Some(locked) = self.locked_frequency_vector.as_ref() {
            return locked.clone();
        }
        let (buffer, _) = self.frequency_buffer.lock_most_recent_buffer();
        let result = buffer.to_vec();
        self.frequency_buffer.unlock_buffer();
        self.locked_buffer_timestamp = 0.0;
        result
    }

    /// Return the linear magnitude at a frequency.
    pub fn get_magnitude_for_frequency(
        &mut self,
        in_frequency: f32,
        in_method: EPeakInterpolationMethod,
    ) -> f32 {
        if !self.b_is_initialized {
            return 0.0;
        }
        let buffer = self.get_query_buffer();
        let (real, imag) = self.perform_interpolation(&buffer, in_method, in_frequency);
        (real * real + imag * imag).sqrt()
    }

    /// Return the magnitude normalized by half the FFT size.
    pub fn get_normalized_magnitude_for_frequency(
        &mut self,
        in_frequency: f32,
        in_method: EPeakInterpolationMethod,
    ) -> f32 {
        let norm = self.current_settings.fft_size as f32 * 0.5;
        if norm > 0.0 {
            self.get_magnitude_for_frequency(in_frequency, in_method) / norm
        } else {
            0.0
        }
    }

    /// Return the phase at a frequency.
    pub fn get_phase_for_frequency(
        &mut self,
        in_frequency: f32,
        in_method: EPeakInterpolationMethod,
    ) -> f32 {
        if !self.b_is_initialized {
            return 0.0;
        }
        let buffer = self.get_query_buffer();
        let (real, imag) = self.perform_interpolation(&buffer, in_method, in_frequency);
        imag.atan2(real)
    }

    /// Extract band values from the most recent complex spectrum.
    pub fn get_bands(
        &mut self,
        in_extractor: &mut dyn ISpectrumBandExtractor,
        out_values: &mut Vec<f32>,
    ) {
        out_values.clear();
        if !self.b_is_initialized {
            return;
        }
        in_extractor.set_spectrum_settings(FSpectrumBandExtractorSpectrumSettings {
            sample_rate: self.sample_rate,
            fft_size: self.fft_size,
            fft_scaling: self.fft_scaling,
            window_type: self.current_settings.window_type,
        });
        let was_locked = self.locked_frequency_vector.is_some();
        let (buffer, timestamp) = if let Some(locked) = self.locked_frequency_vector.as_ref() {
            (locked.clone(), self.locked_buffer_timestamp)
        } else {
            let (most_recent, timestamp) = self.frequency_buffer.lock_most_recent_buffer();
            (most_recent.to_vec(), timestamp)
        };
        if !was_locked {
            self.frequency_buffer.unlock_buffer();
            self.locked_buffer_timestamp = 0.0;
        }
        in_extractor.extract_bands(&buffer, timestamp, out_values);
    }

    /// Lock the current output buffer for consistent sampling.
    pub fn lock_output_buffer(&mut self) {
        if !self.b_is_initialized {
            return;
        }
        if self.locked_frequency_vector.is_some() {
            self.frequency_buffer.unlock_buffer();
            self.locked_buffer_timestamp = 0.0;
        }
        let (buffer, timestamp) = self.frequency_buffer.lock_most_recent_buffer();
        self.locked_frequency_vector = Some(buffer.to_vec());
        self.locked_buffer_timestamp = timestamp;
    }

    /// Unlock the current output buffer.
    pub fn unlock_output_buffer(&mut self) {
        if !self.b_is_initialized {
            return;
        }
        if self.locked_frequency_vector.take().is_some() {
            self.frequency_buffer.unlock_buffer();
            self.locked_buffer_timestamp = 0.0;
        }
    }

    /// Return the locked buffer timestamp.
    pub fn get_locked_buffer_timestamp(&self) -> f64 {
        self.locked_buffer_timestamp
    }

    /// Perform one FFT when enough audio has been pushed.
    pub fn perform_analysis_if_possible(&mut self, b_use_latest_audio: bool) -> bool {
        if !self.is_initialized() {
            return false;
        }
        if self.b_settings_were_updated {
            self.reset_settings();
        }
        let required_size = self.fft_size.max(self.hop_in_samples) as u32;
        if self.input_queue.num() < required_size {
            return false;
        }
        let mut time_domain = self.analysis_time_domain_buffer.clone();
        let window_center_index = if b_use_latest_audio {
            let center = self.sample_counter - (self.fft_size / 2) as i64;
            self.input_queue.set_num(self.fft_size as u32, false);
            self.input_queue
                .pop_slice(&mut time_domain[..self.fft_size as usize]);
            center
        } else {
            let center =
                self.sample_counter - self.input_queue.num() as i64 + (self.fft_size / 2) as i64;
            self.input_queue
                .peek_slice(&mut time_domain[..self.fft_size as usize]);
            self.input_queue.pop_count(self.hop_in_samples as u32);
            center
        };
        let timestamp = window_center_index as f64 / self.sample_rate.max(1.0) as f64;
        self.window.apply_to_buffer(&mut time_domain);
        let mut output = self.frequency_buffer.start_work_on_buffer().clone();
        if let Some(fft) = self.fft.as_mut() {
            fft.forward_real_to_complex(&time_domain, &mut output);
        } else {
            output.fill(0.0);
        }
        let current = self.frequency_buffer.start_work_on_buffer();
        *current = output;
        self.frequency_buffer.stop_work_on_buffer(timestamp);
        true
    }

    /// Return the FFT scaling mode currently selected.
    pub fn get_fft_scaling(&self) -> EFFTScaling {
        self.fft_scaling
    }

    /// Return the current hop size in samples.
    pub fn get_hop_in_samples(&self) -> i32 {
        self.hop_in_samples
    }
}

/// Synchronous wrapper matching the async spectrum analyzer API.
pub struct FAsyncSpectrumAnalyzer {
    analyzer: FSpectrumAnalyzer,
}

/// Create the concrete spectrum band extractor.
pub fn create_spectrum_band_extractor(
    in_settings: FSpectrumBandExtractorSettings,
) -> FSpectrumBandExtractor {
    FSpectrumBandExtractor::new(in_settings)
}

impl Default for FAsyncSpectrumAnalyzer {
    /// Create an uninitialized async wrapper.
    fn default() -> Self {
        Self {
            analyzer: FSpectrumAnalyzer::default(),
        }
    }
}

impl FAsyncSpectrumAnalyzer {
    /// Initialize the wrapper with an explicit FFT backend.
    pub fn with_fft(
        settings: FSpectrumAnalyzerSettings,
        sample_rate: f32,
        fft_algorithm: Option<Box<dyn IFFTAlgorithm>>,
    ) -> Self {
        Self {
            analyzer: FSpectrumAnalyzer::with_fft(settings, sample_rate, fft_algorithm),
        }
    }

    /// Initialize the wrapper with default settings.
    pub fn new(sample_rate: f32) -> Self {
        Self {
            analyzer: FSpectrumAnalyzer::with_fft(
                FSpectrumAnalyzerSettings::default(),
                sample_rate,
                None,
            ),
        }
    }

    /// Initialize the wrapped analyzer.
    pub fn init(&mut self, sample_rate: f32) {
        self.analyzer.init_default(sample_rate);
    }

    /// Initialize the wrapped analyzer with settings.
    pub fn init_with_settings(&mut self, settings: FSpectrumAnalyzerSettings, sample_rate: f32) {
        self.analyzer.init(settings, sample_rate);
    }

    /// Return whether the wrapped analyzer is initialized.
    pub fn is_initialized(&self) -> bool {
        self.analyzer.is_initialized()
    }

    /// Update the wrapped analyzer settings.
    pub fn set_settings(&mut self, settings: FSpectrumAnalyzerSettings) {
        self.analyzer.set_settings(settings);
    }

    /// Return the wrapped analyzer settings.
    pub fn get_settings(&self) -> FSpectrumAnalyzerSettings {
        self.analyzer.get_settings()
    }

    /// Return the linear magnitude at a frequency.
    pub fn get_magnitude_for_frequency(
        &mut self,
        frequency: f32,
        method: EPeakInterpolationMethod,
    ) -> f32 {
        self.analyzer.get_magnitude_for_frequency(frequency, method)
    }

    /// Return the normalized magnitude at a frequency.
    pub fn get_normalized_magnitude_for_frequency(
        &mut self,
        frequency: f32,
        method: EPeakInterpolationMethod,
    ) -> f32 {
        self.analyzer
            .get_normalized_magnitude_for_frequency(frequency, method)
    }

    /// Return the phase at a frequency.
    pub fn get_phase_for_frequency(
        &mut self,
        frequency: f32,
        method: EPeakInterpolationMethod,
    ) -> f32 {
        self.analyzer.get_phase_for_frequency(frequency, method)
    }

    /// Lock the wrapped analyzer output.
    pub fn lock_output_buffer(&mut self) {
        self.analyzer.lock_output_buffer();
    }

    /// Unlock the wrapped analyzer output.
    pub fn unlock_output_buffer(&mut self) {
        self.analyzer.unlock_output_buffer();
    }

    /// Push audio into the wrapped analyzer.
    pub fn push_audio(&mut self, in_buffer: &[f32], num_samples: i32) -> bool {
        self.analyzer.push_audio(in_buffer, num_samples)
    }

    /// Perform one analysis frame.
    pub fn perform_analysis_if_possible(&mut self, b_use_latest_audio: bool) -> bool {
        self.analyzer
            .perform_analysis_if_possible(b_use_latest_audio)
    }

    /// Perform analysis synchronously through the async-compatible entry point.
    pub fn perform_async_analysis_if_possible(&mut self, b_use_latest_audio: bool) -> bool {
        if !self.is_initialized() {
            return false;
        }
        self.analyzer
            .perform_analysis_if_possible(b_use_latest_audio);
        true
    }
}
