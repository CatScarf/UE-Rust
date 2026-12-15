/// Describes how FFT output values are scaled relative to equal-energy input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EFFTScaling {
    None,
    MultipliedByFFTSize,
    MultipliedBySqrtFFTSize,
    DividedByFFTSize,
    DividedBySqrtFFTSize,
}

/// Settings describing an FFT engine instance.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FFFTSettings {
    pub log2_size: i32,
    pub arrays_128_bit_aligned: bool,
    pub enable_hardware_acceleration: bool,
}

/// Interface implemented by windowed FFT algorithms.
pub trait IFFTAlgorithm {
    /// Return the number of real elements in one transform.
    fn size(&self) -> i32;

    /// Return the number of real floats consumed in the forward transform.
    fn num_input_floats(&self) -> i32 {
        self.size()
    }

    /// Return the number of interleaved output floats in the forward transform.
    fn num_output_floats(&self) -> i32 {
        self.size() + 2
    }

    /// Return the forward transform scaling convention.
    fn forward_scaling(&self) -> EFFTScaling;

    /// Return the inverse transform scaling convention.
    fn inverse_scaling(&self) -> EFFTScaling;

    /// Transform real input into interleaved complex output.
    fn forward_real_to_complex(&mut self, in_real: &[f32], out_complex: &mut [f32]);

    /// Transform interleaved complex input into real output.
    fn inverse_complex_to_real(&mut self, in_complex: &[f32], out_real: &mut [f32]);

    /// Transform multiple real inputs into interleaved complex outputs.
    fn batch_forward_real_to_complex(&mut self, in_real: &[&[f32]], out_complex: &mut [&mut [f32]]);

    /// Transform multiple interleaved complex inputs into real outputs.
    fn batch_inverse_complex_to_real(&mut self, in_complex: &[&[f32]], out_real: &mut [&mut [f32]]);
}
