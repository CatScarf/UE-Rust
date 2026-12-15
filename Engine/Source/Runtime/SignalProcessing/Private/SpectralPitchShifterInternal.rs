const TWO_PI: f32 = std::f32::consts::TAU;

/// Multiply two complex numbers.
pub fn complex_multiply(ar: f32, ai: f32, br: f32, bi: f32) -> (f32, f32) {
    (ar * br - ai * bi, ar * bi + ai * br)
}

/// Multiply a complex number by the conjugate of another.
pub fn complex_multiply_conj(ar: f32, ai: f32, br: f32, bi: f32) -> (f32, f32) {
    (ar * br + ai * bi, ai * br - ar * bi)
}

/// Read one padded complex bin with conjugate reflection for negative indices.
pub fn read_bin(spectrum: &[f32], num_bins: i32, idx: i32) -> (f32, f32) {
    if idx >= 0 && idx < num_bins {
        let offset = 2 * idx as usize;
        (
            spectrum.get(offset).copied().unwrap_or(0.0),
            spectrum.get(offset + 1).copied().unwrap_or(0.0),
        )
    } else if idx < 0 && (-1 - idx) < num_bins {
        let mirror = (-1 - idx) as usize;
        let offset = 2 * mirror;
        (
            spectrum.get(offset).copied().unwrap_or(0.0),
            -spectrum.get(offset + 1).copied().unwrap_or(0.0),
        )
    } else {
        (0.0, 0.0)
    }
}

/// Interpolate a complex bin at a fractional index.
pub fn get_bin(spectrum: &[f32], num_bins: i32, index: f32) -> (f32, f32) {
    let index_floor = index.floor() as i32;
    let frac = index - index_floor as f32;
    let (low_r, low_i) = read_bin(spectrum, num_bins, index_floor);
    let (high_r, high_i) = read_bin(spectrum, num_bins, index_floor + 1);
    (
        low_r + (high_r - low_r) * frac,
        low_i + (high_i - low_i) * frac,
    )
}

/// Return interpolated energy at a fractional bin index.
pub fn get_energy(spectrum: &[f32], num_bins: i32, index: f32) -> f32 {
    let index_floor = index.floor() as i32;
    let frac = index - index_floor as f32;
    let (low_r, low_i) = read_bin(spectrum, num_bins, index_floor);
    let (high_r, high_i) = read_bin(spectrum, num_bins, index_floor + 1);
    let low_energy = low_r * low_r + low_i * low_i;
    let high_energy = high_r * high_r + high_i * high_i;
    low_energy + (high_energy - low_energy) * frac
}

/// Build a complex value with the requested energy and phase direction.
pub fn generate_complex(
    energy: f32,
    phase_r: f32,
    phase_i: f32,
    fallback_r: f32,
    fallback_i: f32,
) -> (f32, f32) {
    let mut phase_r = phase_r;
    let mut phase_i = phase_i;
    let mut phase_norm = phase_r * phase_r + phase_i * phase_i;
    if phase_norm <= 0.0 {
        phase_r = fallback_r;
        phase_i = fallback_i;
        phase_norm = phase_r * phase_r + phase_i * phase_i;
    }
    if phase_norm > 0.0 {
        let scale = (energy / phase_norm).sqrt();
        (phase_r * scale, phase_i * scale)
    } else {
        (0.0, 0.0)
    }
}

/// Scale a complex rotation's angle by a multiplier.
pub fn scale_angle(in_r: f32, in_i: f32, multiplier: f32) -> (f32, f32) {
    let magnitude = (in_r * in_r + in_i * in_i).sqrt();
    let phase = in_i.atan2(in_r) * multiplier;
    (magnitude * phase.cos(), magnitude * phase.sin())
}

/// Precompute rotations for a fractional time shift in samples.
pub fn compute_time_shift_rotations(
    out_rotations: &mut Vec<f32>,
    num_bins: i32,
    fft_size: i32,
    shift_samples: f32,
) {
    out_rotations.resize(num_bins.max(0) as usize * 2, 0.0);
    for bin in 0..num_bins.max(0) {
        let phase = -TWO_PI * (bin as f32 + 0.5) * shift_samples / fft_size as f32;
        let offset = 2 * bin as usize;
        out_rotations[offset] = phase.cos();
        out_rotations[offset + 1] = phase.sin();
    }
}

/// Return the rounded number of FFT frames in a hop.
pub fn get_long_vertical_step(fft_size: i32, hop_size: i32) -> i32 {
    assert!(hop_size > 0, "Hop size must be positive");
    (fft_size as f32 / hop_size as f32).round() as i32
}

/// Rough fundamental estimate from the strongest local energy maxima.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FFundamentalPeakEstimate {
    pub bins: i32,
    pub peak_energy: f32,
}

/// Estimate a fundamental from the three strongest local energy peaks.
pub fn estimate_fundamental_peak(energy: &[f32]) -> FFundamentalPeakEstimate {
    let num_bins = energy.len() as i32;
    let mut peaks = [0i32; 3];
    let mut peak_energies = [0.0f32; 3];
    for bin in 1..num_bins.saturating_sub(1) {
        let current = energy[bin as usize];
        if current < energy[(bin - 1) as usize]
            || current <= energy[(bin + 1) as usize]
            || current <= peak_energies[0]
        {
            continue;
        }
        let mut slot = 0usize;
        while slot < 2 && current > peak_energies[slot + 1] {
            peaks[slot] = peaks[slot + 1];
            peak_energies[slot] = peak_energies[slot + 1];
            slot += 1;
        }
        peaks[slot] = bin;
        peak_energies[slot] = current;
    }
    let strongest = peaks[2];
    let reduce_by_spacing = |other_peak: i32| -> i32 {
        let spacing = (strongest - other_peak).abs();
        if spacing > strongest / 8 && spacing < strongest * 7 / 8 {
            let remainder = strongest % spacing;
            let near_multiple = 4 * remainder < spacing || 4 * remainder > 3 * spacing;
            if near_multiple { spacing } else { remainder }
        } else {
            strongest
        }
    };
    let mut peak_estimate = strongest;
    if peak_energies[1] > peak_energies[2] * 0.1 {
        peak_estimate = reduce_by_spacing(peaks[1]);
        if peak_energies[0] > peak_energies[2] * 0.01 {
            peak_estimate = peak_estimate.min(reduce_by_spacing(peaks[0]));
        }
    }
    FFundamentalPeakEstimate {
        bins: peak_estimate,
        peak_energy: peak_energies[2],
    }
}
