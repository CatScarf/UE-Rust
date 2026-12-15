use crate::dsp;

/// Break when the average buffer amplitude exceeds the audibility threshold.
pub fn break_when_audible(in_buffer: &[f32]) {
    let audibility_threshold = dsp::convert_to_linear(-40.0);
    let amplitude = average_abs(in_buffer);
    if amplitude > audibility_threshold {
        debug_assert!(false, "Audio buffer is audible: amplitude {amplitude}");
    }
}

/// Break when the average buffer amplitude exceeds the pain threshold.
pub fn break_when_too_loud(in_buffer: &[f32]) {
    let pain_threshold = dsp::convert_to_linear(3.0);
    let amplitude = average_abs(in_buffer);
    if amplitude > pain_threshold {
        debug_assert!(false, "Audio buffer is too loud: amplitude {amplitude}");
    }
}

/// Compute the average absolute sample value.
fn average_abs(in_buffer: &[f32]) -> f32 {
    if in_buffer.is_empty() {
        return 0.0;
    }
    let sum = in_buffer.iter().map(|sample| sample.abs()).sum::<f32>();
    sum / in_buffer.len() as f32
}
