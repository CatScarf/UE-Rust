use crate::float_array_math;

/// Encode one mono source into ambisonic channels using the supplied gains.
pub fn encode_mono_ambisonic_mix_in(src: &[f32], dst: &mut [&mut [f32]], ambisonic_gains: &[f32]) {
    assert_eq!(
        dst.len(),
        ambisonic_gains.len(),
        "Ambisonic destination and gain counts must match"
    );
    if src.is_empty() {
        return;
    }
    let num_frames = src.len();
    for (channel, gain) in dst.iter_mut().zip(ambisonic_gains.iter()) {
        assert!(
            channel.len() >= num_frames,
            "Ambisonic destination channel is too short"
        );
        float_array_math::array_mix_in(src, &mut channel[..num_frames], *gain);
    }
}

/// Decode ambisonic channels into one mono destination using the supplied gains.
pub fn decode_mono_ambisonic_mix_in(src: &[&[f32]], dst: &mut [f32], ambisonic_gains: &[f32]) {
    assert_eq!(
        src.len(),
        ambisonic_gains.len(),
        "Ambisonic source and gain counts must match"
    );
    let num_frames = dst.len();
    for (channel, gain) in src.iter().zip(ambisonic_gains.iter()) {
        assert!(
            channel.len() >= num_frames,
            "Ambisonic source channel is too short"
        );
        float_array_math::array_mix_in(&channel[..num_frames], dst, *gain);
    }
}

/// Decode ambisonic channels into one mono destination while skipping empty sources.
pub fn decode_mono_ambisonic_sparse_mix_in(
    src: &[&[f32]],
    dst: &mut [f32],
    ambisonic_gains: &[f32],
) {
    assert_eq!(
        src.len(),
        ambisonic_gains.len(),
        "Ambisonic source and gain counts must match"
    );
    let num_frames = dst.len();
    for (channel, gain) in src.iter().zip(ambisonic_gains.iter()) {
        if channel.is_empty() {
            continue;
        }
        assert!(
            channel.len() >= num_frames,
            "Ambisonic source channel is too short"
        );
        float_array_math::array_mix_in(&channel[..num_frames], dst, *gain);
    }
}
