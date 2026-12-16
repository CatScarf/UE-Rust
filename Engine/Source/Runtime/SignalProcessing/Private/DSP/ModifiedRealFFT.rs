use crate::fft_algorithm::{FFFTFactory, IFFTAlgorithm};
use std::f32::consts::PI;

/// Modified real FFT with a half-bin frequency offset.
pub struct FModifiedRealFFT {
    fft: Option<Box<dyn IFFTAlgorithm>>,
    fft_size: i32,
    pre_rotation: Vec<f32>,
    cos_modulated: Vec<f32>,
    sin_modulated: Vec<f32>,
    spec_cos: Vec<f32>,
    spec_sin: Vec<f32>,
    z_full: Vec<f32>,
    spec_p: Vec<f32>,
    spec_q: Vec<f32>,
    tim_p: Vec<f32>,
    tim_q: Vec<f32>,
}

impl Default for FModifiedRealFFT {
    /// Create an uninitialized modified real FFT.
    fn default() -> Self {
        Self {
            fft: None,
            fft_size: 0,
            pre_rotation: Vec::new(),
            cos_modulated: Vec::new(),
            sin_modulated: Vec::new(),
            spec_cos: Vec::new(),
            spec_sin: Vec::new(),
            z_full: Vec::new(),
            spec_p: Vec::new(),
            spec_q: Vec::new(),
            tim_p: Vec::new(),
            tim_q: Vec::new(),
        }
    }
}

impl FModifiedRealFFT {
    /// Create an uninitialized modified real FFT.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initialize with an injected standard real FFT algorithm.
    pub fn initialize_with_fft(
        &mut self,
        in_fft_size: i32,
        fft_algorithm: Option<Box<dyn IFFTAlgorithm>>,
    ) -> bool {
        if in_fft_size <= 0 || !(in_fft_size as u32).is_power_of_two() {
            return false;
        }
        let Some(fft) = fft_algorithm else {
            return false;
        };
        self.fft_size = in_fft_size;
        self.fft = Some(fft);
        self.pre_rotation.resize(in_fft_size as usize * 2, 0.0);
        for sample in 0..in_fft_size {
            let phase = -PI * sample as f32 / in_fft_size as f32;
            self.pre_rotation[2 * sample as usize] = phase.cos();
            self.pre_rotation[2 * sample as usize + 1] = phase.sin();
        }
        let size = in_fft_size as usize;
        self.cos_modulated.resize(size, 0.0);
        self.sin_modulated.resize(size, 0.0);
        self.spec_cos.resize(size + 2, 0.0);
        self.spec_sin.resize(size + 2, 0.0);
        self.z_full.resize(size * 2, 0.0);
        self.spec_p.resize(size + 2, 0.0);
        self.spec_q.resize(size + 2, 0.0);
        self.tim_p.resize(size, 0.0);
        self.tim_q.resize(size, 0.0);
        true
    }

    /// Initialize with the requested power-of-two FFT size using the default factory.
    pub fn initialize(&mut self, in_fft_size: i32) -> bool {
        if in_fft_size <= 0 || !(in_fft_size as u32).is_power_of_two() {
            return false;
        }
        let fft = FFFTFactory::new_fft_for_log2_size(in_fft_size.trailing_zeros() as i32);
        self.initialize_with_fft(in_fft_size, fft)
    }

    /// Return the initialized FFT size.
    pub fn get_fft_size(&self) -> i32 {
        self.fft_size
    }

    /// Return the number of modified complex bins.
    pub fn get_num_bins(&self) -> i32 {
        self.fft_size / 2
    }

    /// Forward transform real input into half-bin-offset complex output.
    pub fn forward_real_to_complex(&mut self, in_real: &[f32], out_complex: &mut [f32]) {
        let size = self.fft_size.max(0) as usize;
        let num_bins = size / 2;
        if in_real.len() < size || out_complex.len() < size {
            return;
        }
        let Some(fft) = self.fft.as_mut() else {
            return;
        };
        for sample in 0..size {
            self.cos_modulated[sample] = in_real[sample] * self.pre_rotation[2 * sample];
            self.sin_modulated[sample] = in_real[sample] * self.pre_rotation[2 * sample + 1];
        }
        fft.forward_real_to_complex(&self.cos_modulated, &mut self.spec_cos);
        fft.forward_real_to_complex(&self.sin_modulated, &mut self.spec_sin);
        for bin in 0..num_bins {
            out_complex[2 * bin] = self.spec_cos[2 * bin] - self.spec_sin[2 * bin + 1];
            out_complex[2 * bin + 1] = self.spec_cos[2 * bin + 1] + self.spec_sin[2 * bin];
        }
    }

    /// Inverse transform half-bin-offset complex input into real output.
    pub fn inverse_complex_to_real(&mut self, in_complex: &[f32], out_real: &mut [f32]) {
        let size = self.fft_size.max(0) as usize;
        let num_bins = size / 2;
        if in_complex.len() < size || out_real.len() < size {
            return;
        }
        let Some(fft) = self.fft.as_mut() else {
            return;
        };
        for bin in 0..num_bins {
            self.z_full[2 * bin] = in_complex[2 * bin];
            self.z_full[2 * bin + 1] = in_complex[2 * bin + 1];
        }
        for bin in num_bins..size {
            let mirror = size - 1 - bin;
            self.z_full[2 * bin] = in_complex[2 * mirror];
            self.z_full[2 * bin + 1] = -in_complex[2 * mirror + 1];
        }
        self.spec_p[0] = self.z_full[0];
        self.spec_p[1] = 0.0;
        self.spec_q[0] = self.z_full[1];
        self.spec_q[1] = 0.0;
        for bin in 1..num_bins {
            let nk = size - bin;
            let zk_r = self.z_full[2 * bin];
            let zk_i = self.z_full[2 * bin + 1];
            let cznk_r = self.z_full[2 * nk];
            let cznk_i = -self.z_full[2 * nk + 1];
            self.spec_p[2 * bin] = (zk_r + cznk_r) * 0.5;
            self.spec_p[2 * bin + 1] = (zk_i + cznk_i) * 0.5;
            let diff_r = zk_r - cznk_r;
            let diff_i = zk_i - cznk_i;
            self.spec_q[2 * bin] = diff_i * 0.5;
            self.spec_q[2 * bin + 1] = -diff_r * 0.5;
        }
        self.spec_p[2 * num_bins] = self.z_full[2 * num_bins];
        self.spec_p[2 * num_bins + 1] = 0.0;
        self.spec_q[2 * num_bins] = self.z_full[2 * num_bins + 1];
        self.spec_q[2 * num_bins + 1] = 0.0;
        fft.inverse_complex_to_real(&self.spec_p, &mut self.tim_p);
        fft.inverse_complex_to_real(&self.spec_q, &mut self.tim_q);
        for sample in 0..size {
            let cos_val = self.pre_rotation[2 * sample];
            let sin_val = -self.pre_rotation[2 * sample + 1];
            out_real[sample] = self.tim_p[sample] * cos_val - self.tim_q[sample] * sin_val;
        }
    }
}
