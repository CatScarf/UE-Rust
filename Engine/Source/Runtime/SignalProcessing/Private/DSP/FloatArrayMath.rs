use crate::dsp::is_nearly_equal;
use crate::interpolated_one_pole::{FInterpolatedHPF, FInterpolatedLPF};

/// Convert signed 16-bit PCM samples to normalized floats.
pub fn array_pcm16_to_float(input: &[i16], output: &mut [f32]) {
    assert!(
        output.len() >= input.len(),
        "Output buffer is shorter than input"
    );
    let scale = 1.0 / i16::MAX as f32;
    for (source, destination) in input.iter().zip(output.iter_mut()) {
        *destination = *source as f32 * scale;
    }
}

/// Apply a linear fade gain to a buffer in place using the UE vector lane pattern.
pub fn array_fade_in_place(buffer: &mut [f32], start: f32, end: f32) {
    if is_nearly_equal(start, end) {
        if start == 0.0 {
            buffer.fill(0.0);
        } else {
            array_multiply_by_constant_in_place(buffer, start);
        }
        return;
    }
    if buffer.is_empty() {
        return;
    }
    let delta = (end - start) / buffer.len() as f32;
    let simd_len = buffer.len() & !3;
    for (index, value) in buffer[..simd_len].iter_mut().enumerate() {
        let gain = index as f32 * delta + start;
        *value *= gain;
    }
    let mut gain = simd_len as f32 * delta + start;
    for value in &mut buffer[simd_len..] {
        *value *= gain;
        gain += delta;
    }
}

/// Apply a linear fade from a separate input buffer into an output buffer.
pub fn array_fade(input: &[f32], start: f32, end: f32, output: &mut [f32]) {
    assert!(
        input.len() <= output.len(),
        "Output buffer is shorter than input"
    );
    let num = input.len();
    if is_nearly_equal(start, end) {
        if start == 0.0 {
            output[..num].fill(0.0);
        } else {
            array_multiply_by_constant(input, start, &mut output[..num]);
        }
        return;
    }
    if num == 0 {
        return;
    }
    let delta = (end - start) / num as f32;
    let simd_len = num & !3;
    for (index, (src, dst)) in input[..simd_len]
        .iter()
        .zip(output[..simd_len].iter_mut())
        .enumerate()
    {
        let gain = index as f32 * delta + start;
        *dst = *src * gain;
    }
    let mut gain = simd_len as f32 * delta + start;
    for (src, dst) in input[simd_len..num]
        .iter()
        .zip(output[simd_len..num].iter_mut())
    {
        *dst = *src * gain;
        gain += delta;
    }
}

/// Convert magnitudes to decibels in place with a floor.
pub fn array_magnitude_to_decibel_in_place(values: &mut [f32], minimum_db: f32) {
    let scale = 20.0 / std::f32::consts::LN_10;
    let minimum = (minimum_db * std::f32::consts::LN_10 / 20.0).exp();
    for value in values {
        let clamped = value.max(minimum);
        *value = clamped.ln() * scale;
    }
}

/// Square every element into the output buffer.
pub fn array_square(input: &[f32], output: &mut [f32]) {
    for (dst, src) in output.iter_mut().zip(input.iter()) {
        *dst = *src * *src;
    }
}

/// Copy the absolute value of every element into the output buffer.
pub fn array_abs(input: &[f32], output: &mut [f32]) {
    for (dst, src) in output.iter_mut().zip(input.iter()) {
        *dst = src.abs();
    }
}

/// Replace every element with its square root.
pub fn array_sqrt_in_place(values: &mut [f32]) {
    for value in values {
        *value = value.sqrt();
    }
}

/// Multiply every element by one constant in place.
pub fn array_multiply_by_constant_in_place(values: &mut [f32], scale: f32) {
    for value in values {
        *value *= scale;
    }
}

/// Multiply every input element by one constant into the output buffer.
pub fn array_multiply_by_constant(input: &[f32], scale: f32, output: &mut [f32]) {
    for (dst, src) in output.iter_mut().zip(input.iter()) {
        *dst = *src * scale;
    }
}

/// Add two buffers element-wise into the output buffer.
pub fn array_sum(left: &[f32], right: &[f32], output: &mut [f32]) {
    for (dst, (l, r)) in output.iter_mut().zip(left.iter().zip(right.iter())) {
        *dst = *l + *r;
    }
}

/// Subtract the right buffer from the left buffer into the output buffer.
pub fn array_subtract(left: &[f32], right: &[f32], output: &mut [f32]) {
    for (dst, (l, r)) in output.iter_mut().zip(left.iter().zip(right.iter())) {
        *dst = *l - *r;
    }
}

/// Compute a scaled sum of two buffers into the output buffer.
pub fn array_weighted_sum(
    left: &[f32],
    left_scale: f32,
    right: &[f32],
    right_scale: f32,
    output: &mut [f32],
) {
    for (dst, (l, r)) in output.iter_mut().zip(left.iter().zip(right.iter())) {
        *dst = *l * left_scale + *r * right_scale;
    }
}

/// Take the element-wise maximum of two buffers into the output buffer.
pub fn array_max(left: &[f32], right: &[f32], output: &mut [f32]) {
    for (dst, (l, r)) in output.iter_mut().zip(left.iter().zip(right.iter())) {
        *dst = l.max(*r);
    }
}

/// Multiply two buffers element-wise in place.
pub fn array_multiply_in_place(left: &mut [f32], right: &[f32]) {
    for (l, r) in left.iter_mut().zip(right.iter()) {
        *l *= *r;
    }
}

/// Mix one buffer into another with a constant gain.
pub fn array_mix_in(input: &[f32], destination: &mut [f32], gain: f32) {
    assert!(
        input.len() == destination.len(),
        "Mixed buffers must have equal length"
    );
    if gain == 0.0 {
        return;
    }
    for (dst, src) in destination.iter_mut().zip(input.iter()) {
        *dst += *src * gain;
    }
}

/// Mix one buffer into another with a linearly interpolated gain.
pub fn array_mix_in_fade(input: &[f32], destination: &mut [f32], start_gain: f32, end_gain: f32) {
    assert!(
        input.len() == destination.len(),
        "Mixed buffers must have equal length"
    );
    if start_gain == end_gain {
        array_mix_in(input, destination, start_gain);
        return;
    }
    let num = input.len();
    if num == 0 {
        return;
    }
    let delta = (end_gain - start_gain) / num as f32;
    let mut gain = start_gain;
    for (dst, src) in destination.iter_mut().zip(input.iter()) {
        *dst += *src * gain;
        gain += delta;
    }
}

/// Apply optional interpolated low-pass and high-pass filters and mix into a destination buffer.
#[allow(clippy::too_many_arguments)]
pub fn array_filter_and_mix_in(
    input: &[f32],
    buffer_to_sum_to: &mut [f32],
    gain: f32,
    num_channels: usize,
    b_enable_lpf: bool,
    lpf_cutoff: f32,
    b_enable_hpf: bool,
    hpf_cutoff: f32,
    lpf: &mut FInterpolatedLPF,
    hpf: &mut FInterpolatedHPF,
    scratch_buffer: &mut [f32],
) {
    if input.len() != buffer_to_sum_to.len() || num_channels == 0 {
        return;
    }
    if !b_enable_lpf && !b_enable_hpf {
        array_mix_in(input, buffer_to_sum_to, gain);
        return;
    }
    let num_samples = input.len();
    if scratch_buffer.len() < num_samples {
        return;
    }
    let scratch = &mut scratch_buffer[..num_samples];
    scratch.copy_from_slice(input);
    let num_frames = (num_samples / num_channels.max(1)) as i32;
    if b_enable_lpf {
        lpf.start_frequency_interpolation(lpf_cutoff, num_frames);
        lpf.process_buffer_in_place(scratch, num_samples);
        lpf.stop_frequency_interpolation();
    }
    if b_enable_hpf {
        hpf.start_frequency_interpolation(hpf_cutoff, num_frames);
        hpf.process_buffer_in_place(scratch, num_samples);
        hpf.stop_frequency_interpolation();
    }
    array_mix_in(scratch, buffer_to_sum_to, gain);
}

/// Subtract one buffer from another in place.
pub fn array_subtract_in_place(left: &mut [f32], right: &[f32]) {
    for (l, r) in left.iter_mut().zip(right.iter()) {
        *l -= *r;
    }
}

#[derive(Clone, Debug, Default)]
struct FRow {
    start_index: usize,
    offset_values: Vec<f32>,
}

/// Sparse contiguous-row matrix transform used by spectral kernels.
#[derive(Clone, Debug, Default)]
pub struct FContiguousSparse2DKernelTransform {
    num_in: usize,
    num_out: usize,
    kernel: Vec<FRow>,
}

impl FContiguousSparse2DKernelTransform {
    /// Create a kernel with the requested input and output element counts.
    pub fn new(num_in_elements: usize, num_out_elements: usize) -> Self {
        Self {
            num_in: num_in_elements,
            num_out: num_out_elements,
            kernel: vec![FRow::default(); num_out_elements],
        }
    }

    /// Return the required input array length.
    pub fn get_num_in_elements(&self) -> usize {
        self.num_in
    }

    /// Return the output array length.
    pub fn get_num_out_elements(&self) -> usize {
        self.num_out
    }

    /// Set the contiguous nonzero values for one kernel row.
    pub fn set_row(&mut self, row_index: usize, start_index: usize, offset_values: &[f32]) {
        if row_index >= self.num_out || start_index >= self.num_in {
            return;
        }
        if let Some(row) = self.kernel.get_mut(row_index) {
            row.start_index = start_index;
            row.offset_values = offset_values.to_vec();
        }
    }

    /// Apply the sparse kernel to an input array.
    pub fn transform_array(&self, in_view: &[f32], out_array: &mut Vec<f32>) {
        let mut output = vec![0.0f32; self.num_out];
        for (row_index, row) in self.kernel.iter().enumerate() {
            let mut value = 0.0f32;
            for (offset, weight) in row.offset_values.iter().enumerate() {
                let index = row.start_index + offset;
                if let Some(sample) = in_view.get(index) {
                    value += *sample * *weight;
                }
            }
            if let Some(slot) = output.get_mut(row_index) {
                *slot = value;
            }
        }
        *out_array = output;
    }
}
