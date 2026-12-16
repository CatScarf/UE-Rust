use crate::audio_fft::{EWindowType, FWindow};
use crate::dsp;
use crate::fft_algorithm::{FFFTFactory, IFFTAlgorithm};

/// Settings for a block correlator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FBlockCorrelatorSettings {
    pub log2_num_values_in_block: i32,
    pub window_type: EWindowType,
    pub b_do_normalize: bool,
}

impl Default for FBlockCorrelatorSettings {
    /// Create the engine default block-correlator settings.
    fn default() -> Self {
        Self {
            log2_num_values_in_block: 10,
            window_type: EWindowType::Blackman,
            b_do_normalize: true,
        }
    }
}

/// FFT-based block cross- and auto-correlator.
pub struct FBlockCorrelator {
    settings: FBlockCorrelatorSettings,
    num_values_in_block: usize,
    num_values_in_fft_real_buffer: usize,
    fft_algorithm: Option<Box<dyn IFFTAlgorithm>>,
    window: FWindow,
    normalization_buffer: Vec<f32>,
    windowed_buffer_a: Vec<f32>,
    windowed_buffer_b: Vec<f32>,
    complex_buffer_a: Vec<f32>,
    complex_buffer_b: Vec<f32>,
}

impl FBlockCorrelator {
    /// Create a correlator using the default FFT factory.
    pub fn with_default_fft(in_settings: FBlockCorrelatorSettings) -> Self {
        let log2_fft_size = in_settings.log2_num_values_in_block.max(0) + 1;
        Self::new(
            in_settings,
            FFFTFactory::new_fft_for_log2_size(log2_fft_size),
        )
    }

    /// Create a correlator with the requested settings and optional FFT.
    pub fn new(
        in_settings: FBlockCorrelatorSettings,
        fft_algorithm: Option<Box<dyn IFFTAlgorithm>>,
    ) -> Self {
        let num_values_in_block = 1usize << in_settings.log2_num_values_in_block.max(0);
        let (num_values_in_fft_real_buffer, num_values_in_fft_complex_buffer) = match &fft_algorithm
        {
            Some(fft) => (
                fft.num_input_floats().max(0) as usize,
                fft.num_output_floats().max(0) as usize,
            ),
            None => (num_values_in_block * 2, num_values_in_block + 2),
        };
        let mut correlator = Self {
            settings: in_settings,
            num_values_in_block,
            num_values_in_fft_real_buffer,
            fft_algorithm,
            window: FWindow::new(in_settings.window_type, num_values_in_block, 1, false),
            normalization_buffer: Vec::new(),
            windowed_buffer_a: vec![0.0; num_values_in_fft_real_buffer],
            windowed_buffer_b: vec![0.0; num_values_in_fft_real_buffer],
            complex_buffer_a: vec![0.0; num_values_in_fft_complex_buffer],
            complex_buffer_b: vec![0.0; num_values_in_fft_complex_buffer],
        };
        correlator.initialize_normalization_buffer();
        correlator
    }

    /// Return the settings used to create the correlator.
    pub fn get_settings(&self) -> FBlockCorrelatorSettings {
        self.settings
    }

    /// Return the number of input values required by a correlation call.
    pub fn get_num_input_values(&self) -> i32 {
        self.num_values_in_block as i32
    }

    /// Return the number of output values produced by a correlation call.
    pub fn get_num_output_values(&self) -> i32 {
        self.num_values_in_fft_real_buffer as i32
    }

    /// Cross-correlate two input blocks into the output block.
    pub fn cross_correlate(&mut self, input_a: &[f32], input_b: &[f32], output: &mut [f32]) {
        assert!(
            output.len() >= self.num_values_in_fft_real_buffer,
            "Block correlator output buffer is too short"
        );
        let num_a = self.num_values_in_block.min(input_a.len());
        let num_b = self.num_values_in_block.min(input_b.len());
        if num_a > 0 && num_b > 0 {
            self.windowed_buffer_a[..num_a].copy_from_slice(&input_a[..num_a]);
            self.windowed_buffer_b[..num_b].copy_from_slice(&input_b[..num_b]);
            self.window.apply_to_buffer(&mut self.windowed_buffer_a);
            self.window.apply_to_buffer(&mut self.windowed_buffer_b);
            self.cyclic_cross_correlate(output);
            if self.settings.b_do_normalize {
                for (value, normalization) in
                    output.iter_mut().zip(self.normalization_buffer.iter())
                {
                    *value *= *normalization;
                }
            }
        }
    }

    /// Auto-correlate one input block into the output block.
    pub fn auto_correlate(&mut self, input: &[f32], output: &mut [f32]) {
        assert!(
            output.len() >= self.num_values_in_fft_real_buffer,
            "Block correlator output buffer is too short"
        );
        let num = self.num_values_in_block.min(input.len());
        if num > 0 {
            self.windowed_buffer_a[..num].copy_from_slice(&input[..num]);
            self.window.apply_to_buffer(&mut self.windowed_buffer_a);
            let input_buffer = std::mem::take(&mut self.windowed_buffer_a);
            self.cyclic_auto_correlate(&input_buffer, output);
            self.windowed_buffer_a = input_buffer;
            if self.settings.b_do_normalize {
                for (value, normalization) in
                    output.iter_mut().zip(self.normalization_buffer.iter())
                {
                    *value *= *normalization;
                }
            }
        }
    }

    /// Perform one cyclic cross-correlation in the frequency domain.
    fn cyclic_cross_correlate(&mut self, output: &mut [f32]) {
        let Some(fft) = self.fft_algorithm.as_mut() else {
            return;
        };
        fft.forward_real_to_complex(&self.windowed_buffer_a, &mut self.complex_buffer_a);
        fft.forward_real_to_complex(&self.windowed_buffer_b, &mut self.complex_buffer_b);
        for pair in self.complex_buffer_b.as_chunks_mut::<2>().0 {
            pair[1] = -pair[1];
        }
        for index in 0..self.complex_buffer_a.len() / 2 {
            let a_real = self.complex_buffer_a[2 * index];
            let a_imag = self.complex_buffer_a[2 * index + 1];
            let b_real = self.complex_buffer_b[2 * index];
            let b_imag = self.complex_buffer_b[2 * index + 1];
            self.complex_buffer_a[2 * index] = a_real * b_real - a_imag * b_imag;
            self.complex_buffer_a[2 * index + 1] = a_real * b_imag + a_imag * b_real;
        }
        fft.inverse_complex_to_real(&self.complex_buffer_a, output);
    }

    /// Perform one cyclic auto-correlation in the frequency domain.
    fn cyclic_auto_correlate(&mut self, input: &[f32], output: &mut [f32]) {
        let Some(fft) = self.fft_algorithm.as_mut() else {
            return;
        };
        fft.forward_real_to_complex(input, &mut self.complex_buffer_a);
        for index in 0..self.complex_buffer_a.len() / 2 {
            let real = self.complex_buffer_a[2 * index];
            let imag = self.complex_buffer_a[2 * index + 1];
            self.complex_buffer_b[2 * index] = real;
            self.complex_buffer_b[2 * index + 1] = -imag;
        }
        for index in 0..self.complex_buffer_a.len() / 2 {
            let a_real = self.complex_buffer_a[2 * index];
            let a_imag = self.complex_buffer_a[2 * index + 1];
            let b_real = self.complex_buffer_b[2 * index];
            let b_imag = self.complex_buffer_b[2 * index + 1];
            self.complex_buffer_a[2 * index] = a_real * b_real - a_imag * b_imag;
            self.complex_buffer_a[2 * index + 1] = a_real * b_imag + a_imag * b_real;
        }
        fft.inverse_complex_to_real(&self.complex_buffer_a, output);
    }

    /// Precompute the inverse autocorrelation of the analysis window.
    fn initialize_normalization_buffer(&mut self) {
        if self.fft_algorithm.is_none() || self.num_values_in_block == 0 {
            return;
        }
        self.normalization_buffer.clear();
        if self.num_values_in_fft_real_buffer > self.num_values_in_block {
            self.normalization_buffer
                .resize(self.num_values_in_fft_real_buffer, 0.0);
            for sample in self
                .normalization_buffer
                .iter_mut()
                .take(self.num_values_in_block)
            {
                *sample = 1.0;
            }
            self.window.apply_to_buffer(&mut self.normalization_buffer);
        }
        let mut correlation_buffer = vec![0.0; self.num_values_in_fft_real_buffer];
        let normalization_buffer = std::mem::take(&mut self.normalization_buffer);
        self.cyclic_auto_correlate(&normalization_buffer, &mut correlation_buffer);
        self.normalization_buffer = normalization_buffer;
        if self.normalization_buffer.len() < self.num_values_in_fft_real_buffer {
            self.normalization_buffer
                .resize(self.num_values_in_fft_real_buffer, 0.0);
        }
        for (index, correlation) in correlation_buffer.iter().copied().enumerate() {
            self.normalization_buffer[index] = if correlation > dsp::SMALL_NUMBER {
                1.0 / correlation
            } else {
                0.0
            };
        }
    }
}
