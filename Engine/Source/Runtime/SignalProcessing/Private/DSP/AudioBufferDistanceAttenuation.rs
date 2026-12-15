use crate::audio_linear_curve::FLinearCurve;
use crate::dsp;
use crate::float_array_math;

/// Settings used to attenuate an audio buffer by distance from a listener.
pub struct FAudioBufferDistanceAttenuationSettings {
    pub distance_range: [f32; 2],
    pub attenuation_db_at_max_range: f32,
    pub attenuation_curve: FLinearCurve,
}

impl Default for FAudioBufferDistanceAttenuationSettings {
    /// Create the UE default distance range, attenuation and empty curve.
    fn default() -> Self {
        Self {
            distance_range: [400.0, 4000.0],
            attenuation_db_at_max_range: -60.0,
            attenuation_curve: FLinearCurve::default(),
        }
    }
}

/// Compute the linear attenuation target for one distance value.
fn compute_next_linear_attenuation(
    settings: &FAudioBufferDistanceAttenuationSettings,
    current_distance: f32,
) -> f32 {
    let denom = (settings.distance_range[1] - settings.distance_range[0]).max(dsp::SMALL_NUMBER);
    let alpha = dsp::clamp(
        (current_distance - settings.distance_range[0]) / denom,
        0.0,
        1.0,
    );
    let mut curve_value = 0.0;
    if settings.attenuation_curve.num() > 0 {
        if !settings.attenuation_curve.eval(alpha, &mut curve_value) {
            curve_value = 0.0;
        }
    } else {
        curve_value = 1.0 - alpha;
    }
    let next_attenuation_db = dsp::lerp(settings.attenuation_db_at_max_range, 0.0, curve_value);
    let mut target_attenuation_linear = 0.0;
    if next_attenuation_db > settings.attenuation_db_at_max_range {
        target_attenuation_linear = dsp::convert_to_linear(next_attenuation_db);
    }
    target_attenuation_linear
}

/// Apply distance attenuation to an interleaved float buffer.
pub fn distance_attenuation_process_audio_f32(
    in_out_buffer: &mut [f32],
    num_channels: u32,
    distance: f32,
    settings: &FAudioBufferDistanceAttenuationSettings,
    in_out_attenuation: &mut f32,
) {
    assert!(!in_out_buffer.is_empty(), "Audio buffer must not be empty");
    assert!(num_channels > 0, "Channel count must be positive");
    assert!(distance >= 0.0, "Distance must be non-negative");
    let channels = num_channels as usize;
    let frame_count = in_out_buffer.len() / channels;
    let target = compute_next_linear_attenuation(settings, distance);
    let num_samples = frame_count * channels;
    let gain = if *in_out_attenuation < 0.0 {
        target
    } else {
        *in_out_attenuation
    };
    float_array_math::array_fade_in_place(&mut in_out_buffer[..num_samples], gain, target);
    *in_out_attenuation = target;
}

/// Apply distance attenuation to an interleaved 16-bit integer buffer.
pub fn distance_attenuation_process_audio_i16(
    in_out_buffer: &mut [i16],
    num_channels: u32,
    distance: f32,
    settings: &FAudioBufferDistanceAttenuationSettings,
    in_out_attenuation: &mut f32,
) {
    assert!(!in_out_buffer.is_empty(), "Audio buffer must not be empty");
    assert!(num_channels > 0, "Channel count must be positive");
    assert!(distance >= 0.0, "Distance must be non-negative");
    let channels = num_channels as usize;
    let frame_count = in_out_buffer.len() / channels;
    let target = compute_next_linear_attenuation(settings, distance);
    let mut gain = if *in_out_attenuation < 0.0 {
        target
    } else {
        *in_out_attenuation
    };
    let delta = (target - gain) / frame_count as f32;
    let mut sample_index = 0;
    for _ in 0..frame_count {
        for channel in 0..channels {
            in_out_buffer[sample_index + channel] =
                (in_out_buffer[sample_index + channel] as f32 * gain) as i16;
        }
        sample_index += channels;
        gain += delta;
    }
    *in_out_attenuation = target;
}
