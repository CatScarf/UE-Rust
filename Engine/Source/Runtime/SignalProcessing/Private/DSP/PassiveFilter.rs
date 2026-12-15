use crate::fft_algorithm::IFFTAlgorithm;

/// Passive filter approximation class.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EClass {
    Butterworth,
    Chebyshev,
}

/// Passive filter response type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EType {
    Lowpass,
    Highpass,
}

/// Parameters for a passive filter response.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FPassiveFilterParams {
    pub class: EClass,
    pub type_: EType,
    pub order: i32,
    pub normalized_cutoff_frequency: f32,
    pub unit_gain: f32,
    pub b_remove_dc: bool,
    pub b_scale_by_offset: bool,
}

impl Default for FPassiveFilterParams {
    /// Create the engine default passive filter parameters.
    fn default() -> Self {
        Self {
            class: EClass::Butterworth,
            type_: EType::Lowpass,
            order: 4,
            normalized_cutoff_frequency: 0.8,
            unit_gain: 1.0,
            b_remove_dc: false,
            b_scale_by_offset: true,
        }
    }
}

/// Evaluate a Chebyshev polynomial of the requested order.
pub fn evaluate_chebyshev_polynomial(frequency_ratio: f32, order: i32) -> f32 {
    if (frequency_ratio - 1.0).abs() <= 1.0e-5 {
        return 1.0;
    }
    match order {
        0 => 1.0,
        1 => frequency_ratio,
        2 => 2.0 * frequency_ratio * frequency_ratio - 1.0,
        _ => {
            let mut temp0 = 2.0 * frequency_ratio * frequency_ratio - 1.0;
            let mut temp1 = frequency_ratio;
            let mut result = temp0;
            for _current_order in 3..=order {
                result = (2.0 * frequency_ratio * temp0) - temp1;
                temp1 = temp0;
                temp0 = result;
            }
            result
        }
    }
}

/// Return the filter gain at a normalized frequency.
pub fn get_gain_for_frequency(normalized_freq: f32, in_params: &FPassiveFilterParams) -> f32 {
    let frequency_ratio = if in_params.type_ == EType::Lowpass {
        normalized_freq / in_params.normalized_cutoff_frequency
    } else {
        in_params.normalized_cutoff_frequency / normalized_freq
    };
    match in_params.class {
        EClass::Chebyshev => {
            let polynomial = evaluate_chebyshev_polynomial(frequency_ratio, in_params.order);
            in_params.unit_gain / (1.0 + polynomial * polynomial).sqrt()
        }
        EClass::Butterworth => {
            let denominator = (1.0 + frequency_ratio.powf(in_params.order as f32 * 2.0)).sqrt();
            in_params.unit_gain / denominator
        }
    }
}

/// Apply a passive filter to a power-of-two signal using the supplied FFT.
pub fn filter_with_fft(
    signal: &mut [f32],
    in_params: &FPassiveFilterParams,
    fft: &mut dyn IFFTAlgorithm,
) -> Result<(), String> {
    if signal.is_empty() || !signal.len().is_power_of_two() {
        return Err("Passive filter signal length must be a power of two".into());
    }
    let mut max_val = signal[0];
    let mut min_val = signal[0];
    if in_params.b_scale_by_offset {
        for value in signal.iter().copied() {
            if max_val < value {
                max_val = value;
            } else if value < min_val {
                min_val = value;
            }
        }
        let scale = 1.0 / ((max_val - min_val) * 2.0);
        let offset = min_val - 1.0;
        for value in signal.iter_mut() {
            *value = (*value - offset) * scale;
        }
    }
    let input_len = fft.num_input_floats().max(0) as usize;
    let mut time_data = vec![0.0f32; input_len];
    let copy_len = signal.len().min(time_data.len());
    if copy_len > 0 {
        time_data[..copy_len].copy_from_slice(&signal[..copy_len]);
    }
    let output_len = fft.num_output_floats().max(0) as usize;
    let mut complex_spectrum = vec![0.0f32; output_len];
    fft.forward_real_to_complex(&time_data, &mut complex_spectrum);
    if in_params.b_remove_dc {
        if let Some(value) = complex_spectrum.first_mut() {
            *value = 0.0;
        }
        if let Some(value) = complex_spectrum.get_mut(1) {
            *value = 0.0;
        }
    }
    let num_bins = output_len / 2;
    if num_bins > 1 {
        for index in 0..num_bins {
            let normalized_freq = index as f32 / (num_bins as f32 - 1.0);
            let gain = get_gain_for_frequency(normalized_freq, in_params);
            if let Some(real) = complex_spectrum.get_mut(2 * index) {
                *real *= gain;
            }
            if let Some(imag) = complex_spectrum.get_mut(2 * index + 1) {
                *imag *= gain;
            }
        }
    }
    let mut output_time = vec![0.0f32; input_len];
    fft.inverse_complex_to_real(&complex_spectrum, &mut output_time);
    if copy_len > 0 {
        signal[..copy_len].copy_from_slice(&output_time[..copy_len]);
    }
    if in_params.b_scale_by_offset {
        let scale = (max_val - min_val) * 2.0;
        let offset = -(min_val - 1.0);
        for value in signal.iter_mut() {
            *value = (*value - offset) * scale;
        }
    }
    Ok(())
}
