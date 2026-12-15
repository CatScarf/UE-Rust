use crate::dsp::is_nearly_equal;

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

/// Subtract one buffer from another in place.
pub fn array_subtract_in_place(left: &mut [f32], right: &[f32]) {
    for (l, r) in left.iter_mut().zip(right.iter()) {
        *l -= *r;
    }
}
