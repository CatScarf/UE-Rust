use crate::convolution_algorithm::{
    FConvolutionSettings, IConvolutionAlgorithm, IConvolutionAlgorithmFactory,
};
use crate::fft_algorithm::{FFFTFactory, FFFTSettings, IFFTAlgorithm};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

pub type FFTRef = Rc<RefCell<Box<dyn IFFTAlgorithm>>>;

/// Settings for a uniform partition convolution.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FUniformPartitionConvolutionSettings {
    pub num_input_channels: i32,
    pub num_output_channels: i32,
    pub num_impulse_responses: i32,
    pub max_num_impulse_response_samples: i32,
}

struct FInput {
    block_size: i32,
    fft: FFTRef,
    input_buffer: Vec<f32>,
    output_buffer: Vec<f32>,
}

impl FInput {
    /// Create one input channel transform.
    fn new(fft: FFTRef) -> Self {
        let (size, num_input_floats, num_output_floats) = {
            let fft = fft.borrow();
            (fft.size(), fft.num_input_floats(), fft.num_output_floats())
        };
        assert!(size > 0, "FFT size must be positive");
        Self {
            block_size: size / 2,
            fft,
            input_buffer: vec![0.0; num_input_floats.max(0) as usize],
            output_buffer: vec![0.0; num_output_floats.max(0) as usize],
        }
    }

    /// Push one block through the overlap-save input transform.
    fn push_block(&mut self, in_samples: &[f32]) {
        let block_size = self.block_size as usize;
        assert!(
            in_samples.len() >= block_size,
            "Input block is shorter than the FFT block size"
        );
        self.input_buffer[block_size..block_size * 2].copy_from_slice(&in_samples[..block_size]);
        self.fft
            .borrow_mut()
            .forward_real_to_complex(&self.input_buffer, &mut self.output_buffer);
        self.input_buffer[..block_size].copy_from_slice(&in_samples[..block_size]);
    }

    /// Return the latest transformed input block.
    fn get_transformed_block(&self) -> &[f32] {
        &self.output_buffer
    }

    /// Clear the sliding input and transform history.
    fn reset(&mut self) {
        self.input_buffer.fill(0.0);
        self.output_buffer.fill(0.0);
    }
}

struct FOutput {
    num_blocks: i32,
    block_size: i32,
    fft: FFTRef,
    head_block_index: i32,
    blocks: Vec<Vec<f32>>,
    output_buffer: Vec<f32>,
}

impl FOutput {
    /// Create one output channel history.
    fn new(in_num_blocks: i32, fft: FFTRef) -> Self {
        let (size, num_input_floats, num_output_floats) = {
            let fft = fft.borrow();
            (fft.size(), fft.num_input_floats(), fft.num_output_floats())
        };
        let block_size = size / 2;
        assert!(block_size > 0, "FFT block size must be positive");
        Self {
            num_blocks: in_num_blocks,
            block_size,
            fft,
            head_block_index: 0,
            blocks: vec![
                vec![0.0; num_output_floats.max(0) as usize];
                in_num_blocks.max(0) as usize
            ],
            output_buffer: vec![0.0; num_input_floats.max(0) as usize],
        }
    }

    /// Return a mutable output block relative to the current head.
    fn get_transformed_block_mut(&mut self, in_block_index: i32) -> &mut [f32] {
        let index = (self.head_block_index + in_block_index) % self.num_blocks;
        &mut self.blocks[index as usize]
    }

    /// Pop the head block without inverse transforming.
    fn pop_block(&mut self) {
        let tail = self.head_block_index;
        self.head_block_index = (self.head_block_index + 1) % self.num_blocks;
        self.blocks[tail as usize].fill(0.0);
    }

    /// Inverse transform the head block and copy the second half to the output.
    fn pop_block_samples(&mut self, out_samples: &mut [f32]) {
        let head = self.head_block_index as usize;
        self.fft
            .borrow_mut()
            .inverse_complex_to_real(&self.blocks[head], &mut self.output_buffer);
        let block_size = self.block_size as usize;
        let copy_count = block_size.min(out_samples.len());
        out_samples[..copy_count]
            .copy_from_slice(&self.output_buffer[block_size..block_size + copy_count]);
        self.pop_block();
    }

    /// Clear every output history block.
    fn reset(&mut self) {
        for block in &mut self.blocks {
            block.fill(0.0);
        }
        self.output_buffer.fill(0.0);
    }
}

struct FImpulseResponse {
    num_blocks: i32,
    block_size: i32,
    fft: FFTRef,
    num_active_blocks: i32,
    num_impulse_response_samples: i32,
    fft_input: Vec<f32>,
    blocks: Vec<Vec<f32>>,
}

impl FImpulseResponse {
    /// Create one partitioned impulse response.
    fn new(in_num_blocks: i32, fft: FFTRef) -> Self {
        let (size, num_output_floats) = {
            let fft = fft.borrow();
            (fft.size(), fft.num_output_floats())
        };
        assert!(size > 0, "FFT size must be positive");
        Self {
            num_blocks: in_num_blocks,
            block_size: size / 2,
            fft,
            num_active_blocks: 0,
            num_impulse_response_samples: 0,
            fft_input: vec![0.0; size as usize],
            blocks: vec![
                vec![0.0; num_output_floats.max(0) as usize];
                in_num_blocks.max(0) as usize
            ],
        }
    }

    /// Partition and transform an impulse response.
    fn set_impulse_response(&mut self, in_samples: &[f32]) {
        let max_num_samples = self.num_blocks * self.block_size;
        let num_samples = (in_samples.len() as i32).min(max_num_samples);
        self.num_impulse_response_samples = num_samples;
        for block in &mut self.blocks {
            block.fill(0.0);
        }
        self.num_active_blocks = if num_samples % self.block_size == 0 {
            num_samples / self.block_size
        } else {
            num_samples / self.block_size + 1
        };
        for block_index in 0..self.num_active_blocks {
            let read_pos = block_index * self.block_size;
            let copy_count =
                self.block_size
                    .min(self.num_impulse_response_samples - read_pos) as usize;
            self.fft_input[..copy_count]
                .copy_from_slice(&in_samples[read_pos as usize..read_pos as usize + copy_count]);
            self.fft_input[copy_count..].fill(0.0);
            let mut block = std::mem::take(&mut self.blocks[block_index as usize]);
            self.fft
                .borrow_mut()
                .forward_real_to_complex(&self.fft_input, &mut block);
            self.blocks[block_index as usize] = block;
        }
    }

    /// Return one transformed impulse-response block.
    fn get_transformed_block(&self, in_block_index: i32) -> &[f32] {
        &self.blocks[in_block_index as usize]
    }

    /// Return the number of active impulse-response blocks.
    fn get_num_active_blocks(&self) -> i32 {
        self.num_active_blocks
    }

    /// Return the impulse-response sample count.
    fn get_num_impulse_response_samples(&self) -> i32 {
        self.num_impulse_response_samples
    }
}

/// FFT-based uniform partition convolution over multiple inputs and outputs.
pub struct FUniformPartitionConvolution {
    settings: FUniformPartitionConvolutionSettings,
    block_size: i32,
    num_fft_output_floats: i32,
    num_blocks: i32,
    transformed_and_scaled_input: Vec<f32>,
    fft: FFTRef,
    inputs: Vec<FInput>,
    outputs: Vec<FOutput>,
    impulse_responses: Vec<FImpulseResponse>,
    non_zero_gains: BTreeMap<(i32, i32, i32), f32>,
    is_output_zero: Vec<bool>,
}

impl FUniformPartitionConvolution {
    /// Create a uniform partition convolution with an injected FFT algorithm.
    pub fn new(
        in_settings: FUniformPartitionConvolutionSettings,
        fft_algorithm: Box<dyn IFFTAlgorithm>,
    ) -> Self {
        let fft: FFTRef = Rc::new(RefCell::new(fft_algorithm));
        let (block_size, num_fft_output_floats) = {
            let fft = fft.borrow();
            (fft.size() / 2, fft.num_output_floats())
        };
        assert!(block_size > 0, "FFT block size must be positive");
        let num_blocks = if in_settings.max_num_impulse_response_samples % block_size == 0 {
            in_settings.max_num_impulse_response_samples / block_size
        } else {
            in_settings.max_num_impulse_response_samples / block_size + 1
        };
        let inputs = (0..in_settings.num_input_channels.max(0))
            .map(|_| FInput::new(Rc::clone(&fft)))
            .collect();
        let impulse_responses = (0..in_settings.num_impulse_responses.max(0))
            .map(|_| FImpulseResponse::new(num_blocks, Rc::clone(&fft)))
            .collect();
        let outputs = (0..in_settings.num_output_channels.max(0))
            .map(|_| FOutput::new(num_blocks, Rc::clone(&fft)))
            .collect();
        let is_output_zero = vec![true; in_settings.num_output_channels.max(0) as usize];
        Self {
            settings: in_settings,
            block_size,
            num_fft_output_floats,
            num_blocks,
            transformed_and_scaled_input: vec![0.0; num_fft_output_floats.max(0) as usize],
            fft,
            inputs,
            outputs,
            impulse_responses,
            non_zero_gains: BTreeMap::new(),
            is_output_zero,
        }
    }

    /// Process one deinterleaved block through all non-zero gain paths.
    pub fn process_audio_block(&mut self, in_samples: &[Vec<f32>], out_samples: &mut [Vec<f32>]) {
        for (index, input) in self.inputs.iter_mut().enumerate() {
            if let Some(samples) = in_samples.get(index) {
                input.push_block(samples);
            }
        }
        for (&(in_index, ir_index, out_index), &gain) in &self.non_zero_gains {
            let num_blocks_to_process = self
                .impulse_responses
                .get(ir_index as usize)
                .map(|response| response.get_num_active_blocks())
                .unwrap_or(0);
            if num_blocks_to_process <= 0 {
                continue;
            }
            if let Some(input) = self.inputs.get(in_index as usize) {
                let source = input.get_transformed_block();
                for (out_sample, source_sample) in self
                    .transformed_and_scaled_input
                    .iter_mut()
                    .zip(source.iter())
                {
                    *out_sample = *source_sample * gain;
                }
            }
            for block_index in 0..num_blocks_to_process {
                let impulse_block = self
                    .impulse_responses
                    .get(ir_index as usize)
                    .map(|response| response.get_transformed_block(block_index))
                    .unwrap_or(&[]);
                if let Some(output) = self.outputs.get_mut(out_index as usize) {
                    let output_block = output.get_transformed_block_mut(block_index);
                    complex_multiply_add(
                        &self.transformed_and_scaled_input,
                        impulse_block,
                        output_block,
                    );
                }
            }
        }
        for (index, output) in self.outputs.iter_mut().enumerate() {
            let Some(destination) = out_samples.get_mut(index) else {
                continue;
            };
            if self.is_output_zero.get(index).copied().unwrap_or(true) {
                let zero_count = destination.len().min(self.block_size.max(0) as usize);
                destination[..zero_count].fill(0.0);
                output.pop_block();
            } else {
                output.pop_block_samples(destination);
            }
        }
    }

    /// Clear all input and output transform histories.
    pub fn reset_audio_history(&mut self) {
        for input in &mut self.inputs {
            input.reset();
        }
        for output in &mut self.outputs {
            output.reset();
        }
    }

    /// Return the maximum supported impulse-response length.
    pub fn get_max_num_impulse_response_samples(&self) -> i32 {
        self.settings.max_num_impulse_response_samples
    }

    /// Return the number of impulse responses.
    pub fn get_num_impulse_responses(&self) -> i32 {
        self.settings.num_impulse_responses
    }

    /// Return one impulse response's sample count.
    pub fn get_num_impulse_response_samples(&self, in_impulse_response_index: i32) -> i32 {
        self.impulse_responses
            .get(in_impulse_response_index as usize)
            .map(|response| response.get_num_impulse_response_samples())
            .unwrap_or(0)
    }

    /// Set one impulse response's samples.
    pub fn set_impulse_response(&mut self, in_impulse_response_index: i32, in_samples: &[f32]) {
        assert!(
            in_samples.len() as i32 <= self.settings.max_num_impulse_response_samples,
            "Impulse response exceeds configured maximum"
        );
        if let Some(response) = self
            .impulse_responses
            .get_mut(in_impulse_response_index as usize)
        {
            response.set_impulse_response(in_samples);
        }
    }

    /// Set one input/impulse/output gain and update zero-output tracking.
    pub fn set_matrix_gain(
        &mut self,
        in_audio_input_index: i32,
        in_impulse_response_index: i32,
        in_audio_output_index: i32,
        in_gain: f32,
    ) {
        let group = (
            in_audio_input_index,
            in_impulse_response_index,
            in_audio_output_index,
        );
        if in_gain == 0.0 {
            self.non_zero_gains.remove(&group);
            if let Some(is_zero) = self.is_output_zero.get_mut(in_audio_output_index as usize) {
                *is_zero = true;
            }
            for &(_, _, output_index) in self.non_zero_gains.keys() {
                if output_index == in_audio_output_index {
                    if let Some(is_zero) =
                        self.is_output_zero.get_mut(in_audio_output_index as usize)
                    {
                        *is_zero = false;
                    }
                    break;
                }
            }
        } else {
            self.non_zero_gains.insert(group, in_gain);
            if let Some(is_zero) = self.is_output_zero.get_mut(in_audio_output_index as usize) {
                *is_zero = false;
            }
        }
    }

    /// Return one input/impulse/output gain.
    pub fn get_matrix_gain(
        &self,
        in_audio_input_index: i32,
        in_impulse_response_index: i32,
        in_audio_output_index: i32,
    ) -> f32 {
        self.non_zero_gains
            .get(&(
                in_audio_input_index,
                in_impulse_response_index,
                in_audio_output_index,
            ))
            .copied()
            .unwrap_or(0.0)
    }

    /// Return the number of blocks in the convolution history.
    pub fn get_num_blocks(&self) -> i32 {
        self.num_blocks
    }

    /// Return the shared FFT output width.
    pub fn get_num_fft_output_floats(&self) -> i32 {
        self.num_fft_output_floats
    }

    /// Return the shared FFT reference.
    pub fn get_fft(&self) -> &FFTRef {
        &self.fft
    }

    /// Return the activation flags for each output.
    pub fn get_is_output_zero(&self) -> &[bool] {
        &self.is_output_zero
    }
}

impl IConvolutionAlgorithm for FUniformPartitionConvolution {
    /// Return the number of samples in an audio block.
    fn get_num_samples_in_block(&self) -> i32 {
        self.block_size
    }

    /// Return the number of audio inputs.
    fn get_num_audio_inputs(&self) -> i32 {
        self.settings.num_input_channels
    }

    /// Return the number of audio outputs.
    fn get_num_audio_outputs(&self) -> i32 {
        self.settings.num_output_channels
    }

    /// Process one block of deinterleaved audio.
    fn process_audio_block(&mut self, in_samples: &[Vec<f32>], out_samples: &mut [Vec<f32>]) {
        FUniformPartitionConvolution::process_audio_block(self, in_samples, out_samples);
    }

    /// Reset internal transform histories.
    fn reset_audio_history(&mut self) {
        FUniformPartitionConvolution::reset_audio_history(self);
    }

    /// Return the maximum impulse-response length.
    fn get_max_num_impulse_response_samples(&self) -> i32 {
        FUniformPartitionConvolution::get_max_num_impulse_response_samples(self)
    }

    /// Return the number of impulse responses.
    fn get_num_impulse_responses(&self) -> i32 {
        FUniformPartitionConvolution::get_num_impulse_responses(self)
    }

    /// Return the sample count of one impulse response.
    fn get_num_impulse_response_samples(&self, in_impulse_response_index: i32) -> i32 {
        FUniformPartitionConvolution::get_num_impulse_response_samples(
            self,
            in_impulse_response_index,
        )
    }

    /// Set one impulse response's samples.
    fn set_impulse_response(&mut self, in_impulse_response_index: i32, in_samples: &[f32]) {
        FUniformPartitionConvolution::set_impulse_response(
            self,
            in_impulse_response_index,
            in_samples,
        );
    }

    /// Set one input/impulse/output matrix gain.
    fn set_matrix_gain(
        &mut self,
        in_audio_input_index: i32,
        in_impulse_response_index: i32,
        in_audio_output_index: i32,
        in_gain: f32,
    ) {
        FUniformPartitionConvolution::set_matrix_gain(
            self,
            in_audio_input_index,
            in_impulse_response_index,
            in_audio_output_index,
            in_gain,
        );
    }

    /// Return one input/impulse/output matrix gain.
    fn get_matrix_gain(
        &self,
        in_audio_input_index: i32,
        in_impulse_response_index: i32,
        in_audio_output_index: i32,
    ) -> f32 {
        FUniformPartitionConvolution::get_matrix_gain(
            self,
            in_audio_input_index,
            in_impulse_response_index,
            in_audio_output_index,
        )
    }
}

/// Accumulate the interleaved complex product of two buffers into an output.
fn complex_multiply_add(left: &[f32], right: &[f32], output: &mut [f32]) {
    let pair_count = output.len().min(left.len()).min(right.len()) / 2;
    for index in 0..pair_count {
        let left_real = left[2 * index];
        let left_imag = left[2 * index + 1];
        let right_real = right[2 * index];
        let right_imag = right[2 * index + 1];
        output[2 * index] += left_real * right_real - left_imag * right_imag;
        output[2 * index + 1] += left_real * right_imag + left_imag * right_real;
    }
}

/// Factory constructing `FUniformPartitionConvolution` instances via `FFFTFactory`.
pub struct FUniformPartitionConvolutionFactory;

impl FUniformPartitionConvolutionFactory {
    /// Convert uniform-partition convolution settings into matching FFT settings.
    pub fn fft_settings_from_convolution_settings(
        in_convolution_settings: &FConvolutionSettings,
    ) -> FFFTSettings {
        let log2_fft_size = if in_convolution_settings.block_num_samples > 0 {
            in_convolution_settings.block_num_samples.trailing_zeros() as i32 + 1
        } else {
            0
        };
        FFFTSettings {
            log2_size: log2_fft_size,
            arrays_128_bit_aligned: true,
            enable_hardware_acceleration: in_convolution_settings.b_enable_hardware_acceleration,
        }
    }
}

impl IConvolutionAlgorithmFactory for FUniformPartitionConvolutionFactory {
    /// Return the factory name matching `UE6`'s `UniformPartitionConvolutionFactory`.
    fn get_factory_name(&self) -> &str {
        "UniformPartitionConvolutionFactory"
    }

    /// Report that CPU partitioned convolution does not require GPU acceleration.
    fn is_hardware_accelerated(&self) -> bool {
        false
    }

    /// Validate channel, IR, power-of-two block size, and backing FFT support.
    fn are_convolution_settings_supported(&self, in_settings: &FConvolutionSettings) -> bool {
        let valid_counts = in_settings.num_input_channels > 0
            && in_settings.num_output_channels > 0
            && in_settings.num_impulse_responses > 0
            && in_settings.max_num_impulse_response_samples > 0;
        let valid_block = in_settings.block_num_samples > 0
            && (in_settings.block_num_samples as u32).is_power_of_two();
        if !valid_counts || !valid_block {
            return false;
        }
        let fft_settings = Self::fft_settings_from_convolution_settings(in_settings);
        FFFTFactory::are_fft_settings_supported(&fft_settings, None)
    }

    /// Construct a `FUniformPartitionConvolution` backed by the default `FFFTFactory`.
    fn new_convolution_algorithm(
        &self,
        in_settings: &FConvolutionSettings,
    ) -> Option<Box<dyn IConvolutionAlgorithm>> {
        if !self.are_convolution_settings_supported(in_settings) {
            return None;
        }
        let fft_settings = Self::fft_settings_from_convolution_settings(in_settings);
        let fft = FFFTFactory::new_fft_algorithm(&fft_settings, None)?;
        let up_settings = FUniformPartitionConvolutionSettings {
            num_input_channels: in_settings.num_input_channels,
            num_output_channels: in_settings.num_output_channels,
            num_impulse_responses: in_settings.num_impulse_responses,
            max_num_impulse_response_samples: in_settings.max_num_impulse_response_samples,
        };
        Some(Box::new(FUniformPartitionConvolution::new(
            up_settings,
            fft,
        )))
    }
}
