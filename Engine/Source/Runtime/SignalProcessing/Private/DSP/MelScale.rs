use crate::float_array_math::{self, FContiguousSparse2DKernelTransform};

const SMALL_NUMBER: f32 = 1.0e-8;

/// Normalization modes for mel spectrum bands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EMelNormalization {
    EqualAmplitude,
    EqualEuclideanNorm,
    #[default]
    EqualEnergy,
}

/// Settings for a linear-spectrum to mel-spectrum kernel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FMelSpectrumKernelSettings {
    pub num_bands: i32,
    pub kernel_min_center_freq: f32,
    pub kernel_max_center_freq: f32,
    pub normalization: EMelNormalization,
    pub band_width_stretch: f32,
}

impl Default for FMelSpectrumKernelSettings {
    /// Initialize the UE mel spectrum defaults.
    fn default() -> Self {
        Self {
            num_bands: 26,
            kernel_min_center_freq: 100.0,
            kernel_max_center_freq: 10000.0,
            normalization: EMelNormalization::EqualEnergy,
            band_width_stretch: 1.0,
        }
    }
}

/// Convert a mel frequency to hertz.
pub fn mel_to_hz(in_mel: f32) -> f32 {
    700.0 * ((in_mel / 1127.0).exp() - 1.0)
}

/// Convert a frequency in hertz to mel.
pub fn hz_to_mel(in_hz: f32) -> f32 {
    1127.0 * (in_hz / 700.0 + 1.0).ln()
}

/// Fill a triangle-shaped row and return its starting bin offset.
fn fill_array_with_triangle(
    in_lower_index: f32,
    in_center_index: f32,
    in_upper_index: f32,
) -> (i32, Vec<f32>) {
    let min_index = in_lower_index.ceil().max(0.0) as i32;
    let max_index = in_upper_index.floor() as i32;
    let num = (max_index - min_index + 1).max(0) as usize;
    if num == 0 {
        return (min_index, Vec::new());
    }
    let lower_scale = 1.0 / (in_center_index - in_lower_index).max(SMALL_NUMBER);
    let upper_scale = 1.0 / (in_upper_index - in_center_index).max(SMALL_NUMBER);
    let mut values = vec![0.0f32; num];
    for (offset, slot) in values.iter_mut().enumerate() {
        let actual_index = (min_index + offset as i32) as f32;
        let value = if actual_index < in_center_index {
            (actual_index - in_lower_index) * lower_scale
        } else {
            (in_upper_index - actual_index) * upper_scale
        };
        *slot = value.max(0.0);
    }
    (min_index, values)
}

/// Build the sparse mel spectrum kernel for an FFT size and sample rate.
pub fn new_mel_spectrum_kernel_transform(
    in_settings: &FMelSpectrumKernelSettings,
    in_fft_size: i32,
    in_sample_rate: f32,
) -> FContiguousSparse2DKernelTransform {
    let min_mel = hz_to_mel(in_settings.kernel_min_center_freq);
    let max_mel = hz_to_mel(in_settings.kernel_max_center_freq);
    let delta_mel = (max_mel - min_mel) / (in_settings.num_bands - 1).max(1) as f32;
    let num_useful_frequency_bins = in_fft_size / 2 + 1;
    let bins_per_hz = in_fft_size as f32 / in_sample_rate;
    let mut previous_mel_center = min_mel - delta_mel;
    let mut current_mel_center = min_mel;
    let mut next_mel_center = min_mel + delta_mel;
    let mut kernel_transform = FContiguousSparse2DKernelTransform::new(
        num_useful_frequency_bins.max(0) as usize,
        in_settings.num_bands.max(0) as usize,
    );
    for mel_band_index in 0..in_settings.num_bands.max(0) {
        let mut lower_band_freq = mel_to_hz(previous_mel_center);
        let mut upper_band_freq = mel_to_hz(next_mel_center);
        let center_band_freq = mel_to_hz(current_mel_center);
        if in_settings.band_width_stretch != 1.0 {
            lower_band_freq = center_band_freq
                + in_settings.band_width_stretch * (lower_band_freq - center_band_freq);
            upper_band_freq = center_band_freq
                + in_settings.band_width_stretch * (upper_band_freq - center_band_freq);
        }
        let lower_fft_bin = lower_band_freq * bins_per_hz;
        let upper_fft_bin = upper_band_freq * bins_per_hz;
        let center_fft_bin = center_band_freq * bins_per_hz;
        let (mut row_offset_index, mut row_offset_values) =
            fill_array_with_triangle(lower_fft_bin, center_fft_bin, upper_fft_bin);
        let norm_denom = match in_settings.normalization {
            EMelNormalization::EqualAmplitude => 1.0,
            EMelNormalization::EqualEuclideanNorm => (0.5 * (upper_fft_bin - lower_fft_bin)).sqrt(),
            EMelNormalization::EqualEnergy => 0.5 * (upper_fft_bin - lower_fft_bin),
        };
        if norm_denom > 0.0 && norm_denom != 1.0 {
            float_array_math::array_multiply_by_constant_in_place(
                &mut row_offset_values,
                1.0 / norm_denom,
            );
        }
        let max_num_row_offset_values =
            (num_useful_frequency_bins - row_offset_index).max(0) as usize;
        if row_offset_values.len() > max_num_row_offset_values {
            row_offset_values.truncate(max_num_row_offset_values);
        }
        if row_offset_index > num_useful_frequency_bins {
            row_offset_index = 0;
        }
        kernel_transform.set_row(
            mel_band_index as usize,
            row_offset_index.max(0) as usize,
            &row_offset_values,
        );
        previous_mel_center = current_mel_center;
        current_mel_center = next_mel_center;
        next_mel_center += delta_mel;
    }
    kernel_transform
}
