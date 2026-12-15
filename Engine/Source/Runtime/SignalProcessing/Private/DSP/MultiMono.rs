use crate::float_array_math;

/// Maximum number of channels accepted by multi-mono helpers.
pub const MAX_STACK_MULTI_MONO_CHANNELS: usize = 128;

/// Mix multi-mono source channels into multi-mono destination channels.
pub fn multi_mono_mix_up_or_down(
    in_src: &[f32],
    in_dst: &mut [f32],
    num_frames: usize,
    mix_gains: &[f32],
    num_src_channels: usize,
    num_dst_channels: usize,
) {
    if num_frames == 0
        || num_src_channels == 0
        || num_dst_channels == 0
        || num_src_channels > MAX_STACK_MULTI_MONO_CHANNELS
        || num_dst_channels > MAX_STACK_MULTI_MONO_CHANNELS
    {
        return;
    }
    if in_src.len() < num_frames * num_src_channels
        || in_dst.len() < num_frames * num_dst_channels
        || mix_gains.len() < num_src_channels * num_dst_channels
    {
        return;
    }
    let src = &in_src[..num_frames * num_src_channels];
    let dst = &mut in_dst[..num_frames * num_dst_channels];
    for (dst_channel, dst_frame) in dst.chunks_exact_mut(num_frames).enumerate() {
        dst_frame.fill(0.0);
        for (src_channel, src_frame) in src.chunks_exact(num_frames).enumerate() {
            let gain = mix_gains[dst_channel + src_channel * num_dst_channels];
            if gain.abs() <= 1.0e-8 {
                continue;
            }
            float_array_math::array_mix_in(src_frame, dst_frame, gain);
        }
    }
}

/// Mix multi-mono source slices into destination slices.
pub fn multi_mono_mix_slices(
    in_src: &[&[f32]],
    in_dst: &mut [&mut [f32]],
    num_frames: usize,
    mix_gains: &[f32],
) {
    let num_src_channels = in_src.len();
    let num_dst_channels = in_dst.len();
    if num_src_channels == 0
        || num_dst_channels == 0
        || in_src.len() > MAX_STACK_MULTI_MONO_CHANNELS
        || in_dst.len() > MAX_STACK_MULTI_MONO_CHANNELS
        || mix_gains.len() < num_src_channels * num_dst_channels
    {
        return;
    }
    for (dst_channel, dst) in in_dst.iter_mut().enumerate() {
        if dst.len() < num_frames {
            continue;
        }
        dst[..num_frames].fill(0.0);
        for (src_channel, src) in in_src.iter().enumerate() {
            let gain = mix_gains[dst_channel + src_channel * num_dst_channels];
            if gain.abs() <= 1.0e-8 {
                continue;
            }
            if src.len() < num_frames {
                continue;
            }
            float_array_math::array_mix_in(&src[..num_frames], &mut dst[..num_frames], gain);
        }
    }
}

/// Mix sparse source slices into destination slices, skipping empty channels.
pub fn multi_mono_sparse_mix_up_or_down(
    in_src: &[&[f32]],
    in_dst: &mut [&mut [f32]],
    num_frames: usize,
    mix_gains: &[f32],
) {
    let num_src_channels = in_src.len();
    let num_dst_channels = in_dst.len();
    if num_src_channels == 0
        || num_dst_channels == 0
        || num_src_channels > MAX_STACK_MULTI_MONO_CHANNELS
        || num_dst_channels > MAX_STACK_MULTI_MONO_CHANNELS
        || mix_gains.len() < num_src_channels * num_dst_channels
    {
        return;
    }
    for (dst_channel, dst) in in_dst.iter_mut().enumerate() {
        if dst.len() < num_frames {
            continue;
        }
        dst[..num_frames].fill(0.0);
        for (src_channel, src) in in_src.iter().enumerate() {
            if src.is_empty() || src.len() < num_frames {
                continue;
            }
            let gain = mix_gains[dst_channel + src_channel * num_dst_channels];
            if gain.abs() <= 1.0e-8 {
                continue;
            }
            float_array_math::array_mix_in(&src[..num_frames], &mut dst[..num_frames], gain);
        }
    }
}
