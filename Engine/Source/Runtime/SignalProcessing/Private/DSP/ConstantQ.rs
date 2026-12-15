use crate::dsp;
use crate::float_array_math::{self, FContiguousSparse2DKernelTransform};

/// Band normalization schemes for pseudo-constant-Q kernels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EPseudoConstantQNormalization {
    EqualAmplitude,
    EqualEuclideanNorm,
    #[default]
    EqualEnergy,
}

/// Settings for pseudo-constant-Q kernel generation.
#[derive(Clone, Debug, PartialEq)]
pub struct FPseudoConstantQKernelSettings {
    pub num_bands: i32,
    pub num_bands_per_octave: f32,
    pub kernel_lowest_center_freq: f32,
    pub band_width_stretch: f32,
    pub normalization: EPseudoConstantQNormalization,
}

impl Default for FPseudoConstantQKernelSettings {
    /// Create the engine default pseudo-constant-Q settings.
    fn default() -> Self {
        Self {
            num_bands: 96,
            num_bands_per_octave: 12.0,
            kernel_lowest_center_freq: 40.0,
            band_width_stretch: 1.0,
            normalization: EPseudoConstantQNormalization::EqualEnergy,
        }
    }
}

/// Settings for one constant-Q band.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FPseudoConstantQBandSettings {
    pub center_freq: f32,
    pub band_width: f32,
    pub fft_size: i32,
    pub sample_rate: f32,
    pub normalization: EPseudoConstantQNormalization,
}

impl Default for FPseudoConstantQBandSettings {
    /// Create a zeroed band settings block.
    fn default() -> Self {
        Self {
            center_freq: 0.0,
            band_width: 0.0,
            fft_size: 0,
            sample_rate: 0.0,
            normalization: EPseudoConstantQNormalization::EqualEnergy,
        }
    }
}

/// Constant-Q center frequency, bandwidth and band-weight helpers.
pub struct FPseudoConstantQ;

impl FPseudoConstantQ {
    /// Return the center frequency of a constant-Q band.
    pub fn get_constant_q_center_frequency(
        in_band_index: i32,
        in_base_frequency: f32,
        in_bands_per_octave: f32,
    ) -> f32 {
        assert!(
            in_bands_per_octave > 0.0,
            "Bands per octave must be positive"
        );
        in_base_frequency * 2.0f32.powf(in_band_index as f32 / in_bands_per_octave)
    }

    /// Return the bandwidth of a constant-Q band.
    pub fn get_constant_q_band_width(
        in_band_center: f32,
        in_bands_per_octave: f32,
        in_band_width_stretch: f32,
    ) -> f32 {
        assert!(
            in_bands_per_octave > 0.0,
            "Bands per octave must be positive"
        );
        in_band_width_stretch * in_band_center * (2.0f32.powf(1.0 / in_bands_per_octave) - 1.0)
    }

    /// Fill an array with one constant-Q band's spectrum weights.
    pub fn fill_array_with_constant_q_band(
        in_settings: &FPseudoConstantQBandSettings,
        out_offset_array: &mut Vec<f32>,
        out_offset_index: &mut i32,
    ) {
        assert!(
            in_settings.sample_rate > 0.0,
            "Band sample rate must be positive"
        );
        assert!(in_settings.fft_size > 0, "FFT size must be positive");
        let num_useful_fft_bins = in_settings.fft_size / 2 + 1;
        *out_offset_index = 0;
        let band_width = in_settings.band_width.max(dsp::SMALL_NUMBER);
        fill_array_with_truncated_gaussian(
            in_settings.center_freq,
            band_width,
            in_settings.fft_size,
            in_settings.sample_rate,
            out_offset_array,
            out_offset_index,
        );
        let mut digital_band_width =
            (1.0 / in_settings.fft_size as f32).max(band_width / in_settings.sample_rate);
        if !out_offset_array.is_empty() {
            let gaussian_sum: f32 = out_offset_array.iter().sum();
            if gaussian_sum < 0.95 {
                out_offset_array.fill(0.0);
                let position = (in_settings.fft_size as f32 * in_settings.center_freq
                    / in_settings.sample_rate)
                    - *out_offset_index as f32;
                let lower_index = position.floor() as i32;
                let upper_index = lower_index + 1;
                let array_len = out_offset_array.len() as i32;
                if lower_index >= 0 && upper_index < array_len {
                    let lower_value = 1.0 - (position - lower_index as f32);
                    out_offset_array[lower_index as usize] = lower_value;
                    out_offset_array[upper_index as usize] = 1.0 - lower_value;
                    digital_band_width = 1.0 / in_settings.fft_size as f32;
                } else if lower_index >= 0 && lower_index < array_len {
                    out_offset_array[lower_index as usize] = 1.0;
                    digital_band_width = 1.0 / in_settings.fft_size as f32;
                } else if upper_index >= 0 && upper_index < array_len {
                    out_offset_array[upper_index as usize] = 1.0;
                    digital_band_width = 1.0 / in_settings.fft_size as f32;
                }
            }
        }
        let norm_denom = match in_settings.normalization {
            EPseudoConstantQNormalization::EqualAmplitude => 1.0,
            EPseudoConstantQNormalization::EqualEuclideanNorm => {
                (digital_band_width * in_settings.fft_size as f32 * (dsp::PI * 2.0).sqrt()).sqrt()
            }
            EPseudoConstantQNormalization::EqualEnergy => {
                digital_band_width * in_settings.fft_size as f32 * (dsp::PI * 2.0).sqrt()
            }
        };
        if norm_denom > 0.0 && norm_denom != 1.0 {
            float_array_math::array_multiply_by_constant_in_place(
                out_offset_array,
                1.0 / norm_denom,
            );
        }
        if *out_offset_index >= num_useful_fft_bins {
            *out_offset_index = 0;
            out_offset_array.clear();
        } else if *out_offset_index + out_offset_array.len() as i32 > num_useful_fft_bins {
            out_offset_array.truncate((num_useful_fft_bins - *out_offset_index) as usize);
        }
    }
}

/// Build a pseudo-constant-Q transform kernel for an FFT size and sample rate.
pub fn new_pseudo_constant_q_kernel_transform(
    in_settings: &FPseudoConstantQKernelSettings,
    in_fft_size: i32,
    in_sample_rate: f32,
) -> FContiguousSparse2DKernelTransform {
    assert!(in_sample_rate > 0.0, "Sample rate must be positive");
    assert!(in_fft_size > 0, "FFT size must be positive");
    let num_useful_fft_bins = (in_fft_size / 2 + 1) as usize;
    let mut transform = FContiguousSparse2DKernelTransform::new(
        num_useful_fft_bins,
        in_settings.num_bands.max(0) as usize,
    );
    let mut band_settings = FPseudoConstantQBandSettings {
        fft_size: in_fft_size,
        sample_rate: in_sample_rate,
        normalization: in_settings.normalization,
        ..FPseudoConstantQBandSettings::default()
    };
    for band_index in 0..in_settings.num_bands.max(0) {
        band_settings.center_freq = FPseudoConstantQ::get_constant_q_center_frequency(
            band_index,
            in_settings.kernel_lowest_center_freq,
            in_settings.num_bands_per_octave,
        );
        band_settings.band_width = FPseudoConstantQ::get_constant_q_band_width(
            band_settings.center_freq,
            in_settings.num_bands_per_octave,
            in_settings.band_width_stretch,
        );
        if band_settings.center_freq - band_settings.band_width > in_sample_rate {
            continue;
        }
        if band_settings.center_freq > 2.0 * in_sample_rate {
            continue;
        }
        let mut offset_band_weights = Vec::new();
        let mut offset_band_weights_index = 0;
        FPseudoConstantQ::fill_array_with_constant_q_band(
            &band_settings,
            &mut offset_band_weights,
            &mut offset_band_weights_index,
        );
        if offset_band_weights_index >= 0 {
            transform.set_row(
                band_index as usize,
                offset_band_weights_index as usize,
                &offset_band_weights,
            );
        }
    }
    transform
}

/// Fill a truncated Gaussian band weight array.
fn fill_array_with_truncated_gaussian(
    in_center_freq: f32,
    in_band_width: f32,
    in_fft_size: i32,
    in_sample_rate: f32,
    out_offset_array: &mut Vec<f32>,
    out_offset_index: &mut i32,
) {
    assert!(in_band_width > 0.0, "Band width must be positive");
    assert!(in_fft_size > 0, "FFT size must be positive");
    assert!(
        in_center_freq >= 0.0,
        "Center frequency must be non-negative"
    );
    assert!(in_sample_rate > 0.0, "Sample rate must be positive");
    let significant_half_band_width = in_band_width * (-2.0 * dsp::SMALL_NUMBER.ln()).sqrt();
    let lowest_significant_freq =
        (in_center_freq - significant_half_band_width).clamp(0.0, in_sample_rate / 2.0);
    let highest_significant_freq =
        (in_center_freq + significant_half_band_width).clamp(0.0, in_sample_rate / 2.0);
    let lowest_significant_index =
        (in_fft_size as f32 * lowest_significant_freq / in_sample_rate).ceil() as i32;
    let highest_significant_index =
        (in_fft_size as f32 * highest_significant_freq / in_sample_rate).floor() as i32;
    let mut num = highest_significant_index - lowest_significant_index + 1;
    if num < 1 {
        num = 1;
    }
    *out_offset_index = lowest_significant_index;
    out_offset_array.clear();
    out_offset_array.resize(num as usize, 0.0);
    let bandwidth_squared = in_band_width * in_band_width;
    for (index, value) in out_offset_array.iter_mut().enumerate() {
        let fft_bin_hz = (index + lowest_significant_index as usize) as f32 * in_sample_rate
            / in_fft_size as f32;
        let delta_hz = fft_bin_hz - in_center_freq;
        *value = (-0.5 * (delta_hz * delta_hz) / bandwidth_squared).exp();
        if !value.is_finite() {
            *value = 0.0;
        }
    }
}
