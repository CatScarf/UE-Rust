use crate::audio_fft::{ESpectrumType, EWindowType, FWindow};
use crate::audio_fft::{ceil_log2, scale_power_spectrum_in_place};
use crate::constant_q::{
    EPseudoConstantQNormalization, FPseudoConstantQKernelSettings,
    new_pseudo_constant_q_kernel_transform,
};
use crate::fft_algorithm::{EFFTScaling, FFFTFactory, IFFTAlgorithm};
use crate::float_array_math;
use crate::float_array_math::FContiguousSparse2DKernelTransform;

/// Magnitude scaling applied to the constant-Q output.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EConstantQScaling {
    #[default]
    Linear,
    Decibel,
}

/// Settings for the constant-Q analyzer.
#[derive(Clone, Debug, PartialEq)]
pub struct FConstantQAnalyzerSettings {
    pub num_bands: i32,
    pub num_bands_per_octave: f32,
    pub kernel_lowest_center_freq: f32,
    pub band_width_stretch: f32,
    pub normalization: EPseudoConstantQNormalization,
    pub fft_size: i32,
    pub window_type: EWindowType,
    pub spectrum_type: ESpectrumType,
    pub scaling: EConstantQScaling,
}

impl Default for FConstantQAnalyzerSettings {
    /// Create the engine default constant-Q analyzer settings.
    fn default() -> Self {
        Self {
            num_bands: 96,
            num_bands_per_octave: 12.0,
            kernel_lowest_center_freq: 40.0,
            band_width_stretch: 1.0,
            normalization: EPseudoConstantQNormalization::EqualEnergy,
            fft_size: 1024,
            window_type: EWindowType::Blackman,
            spectrum_type: ESpectrumType::PowerSpectrum,
            scaling: EConstantQScaling::Decibel,
        }
    }
}

impl FConstantQAnalyzerSettings {
    /// Convert analyzer settings into pseudo-constant-Q kernel settings.
    pub fn to_kernel_settings(&self) -> FPseudoConstantQKernelSettings {
        FPseudoConstantQKernelSettings {
            num_bands: self.num_bands,
            num_bands_per_octave: self.num_bands_per_octave,
            kernel_lowest_center_freq: self.kernel_lowest_center_freq,
            band_width_stretch: self.band_width_stretch,
            normalization: self.normalization,
        }
    }
}

/// Pseudo constant-Q analyzer built on an FFT and a sparse kernel transform.
pub struct FConstantQAnalyzer {
    settings: FConstantQAnalyzerSettings,
    sample_rate: f32,
    actual_fft_size: i32,
    num_useful_fft_bins: i32,
    window: FWindow,
    windowed_samples: Vec<f32>,
    complex_spectrum: Vec<f32>,
    real_spectrum: Vec<f32>,
    fft: Option<Box<dyn IFFTAlgorithm>>,
    cqt_transform: FContiguousSparse2DKernelTransform,
}

impl FConstantQAnalyzer {
    /// Create an analyzer using the default FFT factory.
    pub fn new(in_settings: FConstantQAnalyzerSettings, in_sample_rate: f32) -> Self {
        let fft = FFFTFactory::new_fft_for_log2_size(ceil_log2(in_settings.fft_size));
        Self::with_fft(in_settings, in_sample_rate, fft)
    }

    /// Create an analyzer with an optional explicit FFT backend.
    pub fn with_fft(
        in_settings: FConstantQAnalyzerSettings,
        in_sample_rate: f32,
        fft_algorithm: Option<Box<dyn IFFTAlgorithm>>,
    ) -> Self {
        assert!(in_settings.fft_size >= 8, "FFT size must be at least 8");
        assert!(in_sample_rate > 0.0, "Sample rate must be positive");
        let actual_fft_size = 1 << ceil_log2(in_settings.fft_size);
        let num_useful_fft_bins = actual_fft_size / 2 + 1;
        let window = FWindow::new(
            in_settings.window_type,
            in_settings.fft_size as usize,
            1,
            false,
        );
        let cqt_transform = new_pseudo_constant_q_kernel_transform(
            &in_settings.to_kernel_settings(),
            actual_fft_size,
            in_sample_rate,
        );
        let (windowed_len, complex_len, real_len) = match &fft_algorithm {
            Some(fft) => {
                let windowed_len = fft.num_input_floats().max(0) as usize;
                let complex_len = fft.num_output_floats().max(0) as usize;
                (windowed_len, complex_len, complex_len / 2)
            }
            None => (in_settings.fft_size.max(0) as usize, 0, 0),
        };
        Self {
            settings: in_settings,
            sample_rate: in_sample_rate,
            actual_fft_size,
            num_useful_fft_bins,
            window,
            windowed_samples: vec![0.0; windowed_len],
            complex_spectrum: vec![0.0; complex_len],
            real_spectrum: vec![0.0; real_len],
            fft: fft_algorithm,
            cqt_transform,
        }
    }

    /// Calculate the constant-Q transform of one input frame.
    pub fn calculate_cqt(&mut self, in_samples: &[f32], out_cqt: &mut Vec<f32>) {
        let fft_size = self.settings.fft_size.max(0) as usize;
        let copy_count = fft_size
            .min(in_samples.len())
            .min(self.windowed_samples.len());
        if copy_count > 0 {
            self.windowed_samples[..copy_count].copy_from_slice(&in_samples[..copy_count]);
        }
        if self.windowed_samples.len() < fft_size {
            self.windowed_samples.resize(fft_size, 0.0);
        }
        for sample in self
            .windowed_samples
            .iter_mut()
            .skip(copy_count)
            .take(fft_size.saturating_sub(copy_count))
        {
            *sample = 0.0;
        }
        self.window.apply_to_buffer(&mut self.windowed_samples);
        let Some(fft) = self.fft.as_mut() else {
            return;
        };
        fft.forward_real_to_complex(&self.windowed_samples, &mut self.complex_spectrum);
        let forward_scaling = fft.forward_scaling();
        array_complex_to_power(&self.complex_spectrum, &mut self.real_spectrum);
        scale_power_spectrum_in_place(
            self.actual_fft_size,
            forward_scaling,
            EFFTScaling::None,
            &mut self.real_spectrum,
        );
        if self.settings.spectrum_type == ESpectrumType::MagnitudeSpectrum {
            float_array_math::array_sqrt_in_place(&mut self.real_spectrum);
        }
        self.cqt_transform
            .transform_array(&self.real_spectrum, out_cqt);
        if self.settings.scaling == EConstantQScaling::Decibel {
            if self.settings.spectrum_type == ESpectrumType::MagnitudeSpectrum {
                float_array_math::array_magnitude_to_decibel_in_place(out_cqt, -90.0);
            } else {
                array_power_to_decibel_in_place(out_cqt, -90.0);
            }
        }
    }

    /// Return the settings used to construct the analyzer.
    pub fn get_settings(&self) -> &FConstantQAnalyzerSettings {
        &self.settings
    }

    /// Return the analyzer sample rate.
    pub fn get_sample_rate(&self) -> f32 {
        self.sample_rate
    }

    /// Return the actual FFT size after power-of-two rounding.
    pub fn get_actual_fft_size(&self) -> i32 {
        self.actual_fft_size
    }

    /// Return the number of useful real-FFT bins.
    pub fn get_num_useful_fft_bins(&self) -> i32 {
        self.num_useful_fft_bins
    }
}

/// Convert an interleaved complex spectrum into power values.
fn array_complex_to_power(in_complex: &[f32], out_power: &mut [f32]) {
    for (index, output) in out_power.iter_mut().enumerate() {
        let real = in_complex.get(2 * index).copied().unwrap_or(0.0);
        let imag = in_complex.get(2 * index + 1).copied().unwrap_or(0.0);
        *output = real * real + imag * imag;
    }
}

/// Convert power values to decibels with a minimum floor.
fn array_power_to_decibel_in_place(values: &mut [f32], minimum_db: f32) {
    let minimum = (minimum_db * std::f32::consts::LN_10 / 10.0).exp();
    let scale = 10.0 / std::f32::consts::LN_10;
    for value in values.iter_mut() {
        *value = (*value).max(minimum).ln() * scale;
    }
}
