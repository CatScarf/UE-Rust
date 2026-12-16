use crate::fft_algorithm::{EFFTScaling, FFFTSettings, IFFTAlgorithm, IFFTAlgorithmFactory};
use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};
use std::sync::Arc;

/// Cached plans and scratch buffers for a power-of-two real-to-complex FFT.
struct FRustRealFftCore {
    fft_size: usize,
    forward_fft: Arc<dyn Fft<f32>>,
    inverse_fft: Arc<dyn Fft<f32>>,
    complex_scratch: Vec<Complex<f32>>,
    planner_scratch: Vec<Complex<f32>>,
}

impl FRustRealFftCore {
    /// Allocate planner state and scratch buffers for one transform length.
    fn new(log2_size: i32) -> Self {
        let clamped_log2 = log2_size.clamp(1, 24) as u32;
        let fft_size = 1usize << clamped_log2;
        let mut planner = FftPlanner::<f32>::new();
        let forward_fft = planner.plan_fft_forward(fft_size);
        let inverse_fft = planner.plan_fft_inverse(fft_size);
        let scratch_len = forward_fft
            .get_inplace_scratch_len()
            .max(inverse_fft.get_inplace_scratch_len());
        Self {
            fft_size,
            forward_fft,
            inverse_fft,
            complex_scratch: vec![Complex::new(0.0, 0.0); fft_size],
            planner_scratch: vec![Complex::new(0.0, 0.0); scratch_len],
        }
    }

    /// Compute unnormalized real-to-complex DFT packed as interleaved bins.
    fn forward_real_to_complex(&mut self, in_real: &[f32], out_complex: &mut [f32]) {
        let n = self.fft_size;
        let copy_len = n.min(in_real.len());
        for (dst, src) in self.complex_scratch[..copy_len]
            .iter_mut()
            .zip(in_real[..copy_len].iter())
        {
            *dst = Complex::new(*src, 0.0);
        }
        for dst in &mut self.complex_scratch[copy_len..n] {
            *dst = Complex::new(0.0, 0.0);
        }
        self.forward_fft
            .process_with_scratch(&mut self.complex_scratch, &mut self.planner_scratch);
        let max_bins = (out_complex.len() / 2).min(n / 2 + 1);
        for (bin, value) in out_complex[..max_bins * 2]
            .as_chunks_mut::<2>()
            .0
            .iter_mut()
            .zip(self.complex_scratch[..max_bins].iter())
        {
            bin[0] = value.re;
            bin[1] = value.im;
        }
        if out_complex.len() > 1 {
            out_complex[1] = 0.0;
        }
        if out_complex.len() > n + 1 {
            out_complex[n + 1] = 0.0;
        }
    }

    /// Reconstruct a real signal scaled by the inverse transform length.
    fn inverse_complex_to_real(&mut self, in_complex: &[f32], out_real: &mut [f32]) {
        let n = self.fft_size;
        self.complex_scratch[0] = Complex::new(in_complex.first().copied().unwrap_or(0.0), 0.0);
        let half = n / 2;
        for k in 1..half {
            let re = in_complex.get(2 * k).copied().unwrap_or(0.0);
            let im = in_complex.get(2 * k + 1).copied().unwrap_or(0.0);
            let value = Complex::new(re, im);
            self.complex_scratch[k] = value;
            self.complex_scratch[n - k] = value.conj();
        }
        if n >= 2 {
            self.complex_scratch[half] =
                Complex::new(in_complex.get(n).copied().unwrap_or(0.0), 0.0);
        }
        self.inverse_fft
            .process_with_scratch(&mut self.complex_scratch, &mut self.planner_scratch);
        let inv_n = 1.0 / n as f32;
        let out_len = n.min(out_real.len());
        for (dst, src) in out_real[..out_len]
            .iter_mut()
            .zip(self.complex_scratch[..out_len].iter())
        {
            *dst = src.re * inv_n;
        }
    }
}

/// Real-to-complex FFT algorithm matching UE vector FFT scaling and packing.
pub struct FVectorRealToComplexFFT {
    core: FRustRealFftCore,
}

impl FVectorRealToComplexFFT {
    /// Minimum log2 FFT size supported directly by `FVectorFFTFactory`.
    pub const MIN_LOG2_FFT_SIZE: i32 = 5;
    /// Maximum log2 FFT size supported directly by `FVectorFFTFactory`.
    pub const MAX_LOG2_FFT_SIZE: i32 = 17;

    /// Construct a real-to-complex FFT of size `1 << in_log2_fft_size`.
    pub fn new(in_log2_fft_size: i32) -> Self {
        Self {
            core: FRustRealFftCore::new(in_log2_fft_size),
        }
    }
}

impl IFFTAlgorithm for FVectorRealToComplexFFT {
    /// Return the time-domain FFT length.
    fn size(&self) -> i32 {
        self.core.fft_size as i32
    }

    /// Report unnormalized DFT forward scaling matching UE's vector FFT.
    fn forward_scaling(&self) -> EFFTScaling {
        EFFTScaling::MultipliedBySqrtFFTSize
    }

    /// Report `1/N` IDFT inverse scaling matching UE's vector FFT.
    fn inverse_scaling(&self) -> EFFTScaling {
        EFFTScaling::DividedBySqrtFFTSize
    }

    /// Execute one real-to-complex transform into `Size + 2` interleaved floats.
    fn forward_real_to_complex(&mut self, in_real: &[f32], out_complex: &mut [f32]) {
        self.core.forward_real_to_complex(in_real, out_complex);
    }

    /// Execute one complex-to-real inverse transform into `Size` real samples.
    fn inverse_complex_to_real(&mut self, in_complex: &[f32], out_real: &mut [f32]) {
        self.core.inverse_complex_to_real(in_complex, out_real);
    }

    /// Transform a batch of real frames independently.
    fn batch_forward_real_to_complex(
        &mut self,
        in_real: &[&[f32]],
        out_complex: &mut [&mut [f32]],
    ) {
        for (input, output) in in_real.iter().zip(out_complex.iter_mut()) {
            self.forward_real_to_complex(input, output);
        }
    }

    /// Inverse-transform a batch of complex spectra independently.
    fn batch_inverse_complex_to_real(
        &mut self,
        in_complex: &[&[f32]],
        out_real: &mut [&mut [f32]],
    ) {
        for (input, output) in in_complex.iter().zip(out_real.iter_mut()) {
            self.inverse_complex_to_real(input, output);
        }
    }
}

/// Primary FFT algorithm factory matching `FVectorFFTFactory` priority and settings.
pub struct FVectorFFTFactory;

impl IFFTAlgorithmFactory for FVectorFFTFactory {
    /// Return the registered factory identifier.
    fn get_factory_name(&self) -> &str {
        "FVectorFFTFactory"
    }

    /// Report that this CPU implementation does not use GPU/DSP hardware offload.
    fn is_hardware_accelerated(&self) -> bool {
        false
    }

    /// Report whether callers may pass non-128-bit-aligned slices safely.
    fn expects_128_bit_aligned_arrays(&self) -> bool {
        false
    }

    /// Validate log2 size bounds and alignment preference matching UE vector FFT.
    fn are_fft_settings_supported(&self, in_settings: &FFFTSettings) -> bool {
        in_settings.log2_size >= FVectorRealToComplexFFT::MIN_LOG2_FFT_SIZE
            && in_settings.log2_size <= FVectorRealToComplexFFT::MAX_LOG2_FFT_SIZE
            && in_settings.arrays_128_bit_aligned
    }

    /// Construct a `FVectorRealToComplexFFT` if settings are supported.
    fn new_fft_algorithm(&self, in_settings: &FFFTSettings) -> Option<Box<dyn IFFTAlgorithm>> {
        if self.are_fft_settings_supported(in_settings) {
            Some(Box::new(FVectorRealToComplexFFT::new(
                in_settings.log2_size,
            )))
        } else {
            None
        }
    }
}

/// Fallback software FFT factory serving small or unaligned FFT configurations.
pub(crate) struct FFallbackFFTFactory;

impl IFFTAlgorithmFactory for FFallbackFFTFactory {
    /// Return the lower-priority fallback name recognized by `FFFTFactory`.
    fn get_factory_name(&self) -> &str {
        "OriginalFFT_Deprecated"
    }

    /// Report that this fallback implementation runs on CPU.
    fn is_hardware_accelerated(&self) -> bool {
        false
    }

    /// Report no 128-bit alignment requirement.
    fn expects_128_bit_aligned_arrays(&self) -> bool {
        false
    }

    /// Accept any power-of-two transform length from 2 up to `2^20`.
    fn are_fft_settings_supported(&self, in_settings: &FFFTSettings) -> bool {
        (1..=20).contains(&in_settings.log2_size)
    }

    /// Construct an FFT instance backed by the same planner for fallback sizes.
    fn new_fft_algorithm(&self, in_settings: &FFFTSettings) -> Option<Box<dyn IFFTAlgorithm>> {
        if self.are_fft_settings_supported(in_settings) {
            Some(Box::new(FVectorRealToComplexFFT::new(
                in_settings.log2_size,
            )))
        } else {
            None
        }
    }
}
