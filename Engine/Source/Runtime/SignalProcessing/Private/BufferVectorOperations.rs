/// Apply per-channel gains to an interleaved buffer.
fn apply_channel_gain(buffer: &mut [f32], channels: usize, gains: &[f32]) {
    if channels == 0 || gains.len() < channels {
        return;
    }
    for frame in buffer.chunks_mut(channels) {
        for (channel, sample) in frame.iter_mut().enumerate() {
            if let Some(gain) = gains.get(channel) {
                *sample *= *gain;
            }
        }
    }
}

/// Apply ramped per-channel gains in four-float vector blocks.
fn apply_channel_gain_ramped(
    buffer: &mut [f32],
    channels: usize,
    start_gains: &[f32],
    end_gains: &[f32],
) {
    if channels == 0 || start_gains.len() < channels || end_gains.len() < channels {
        return;
    }
    let blocks = buffer.len() / 4;
    if blocks == 0 {
        return;
    }
    let mut gains = start_gains[..channels].to_vec();
    let deltas: Vec<f32> = start_gains
        .iter()
        .zip(end_gains)
        .map(|(start, end)| (*end - *start) / blocks as f32)
        .collect();
    for chunk in buffer.chunks_mut(4) {
        for (offset, sample) in chunk.iter_mut().enumerate() {
            let channel = offset % channels;
            if let Some(gain) = gains.get(channel) {
                *sample *= *gain;
            }
        }
        for (gain, delta) in gains.iter_mut().zip(&deltas) {
            *gain += *delta;
        }
    }
}

/// Apply two-channel gains to an interleaved stereo buffer.
pub fn apply_2channel_gain(buffer: &mut [f32], gains: &[f32]) {
    apply_channel_gain(buffer, 2, gains);
}

/// Apply ramped two-channel gains to an interleaved stereo buffer.
pub fn apply_2channel_gain_ramped(buffer: &mut [f32], start_gains: &[f32], end_gains: &[f32]) {
    apply_channel_gain_ramped(buffer, 2, start_gains, end_gains);
}

/// Apply four-channel gains to an interleaved quad buffer.
pub fn apply_4channel_gain(buffer: &mut [f32], gains: &[f32]) {
    apply_channel_gain(buffer, 4, gains);
}

/// Apply ramped four-channel gains to an interleaved quad buffer.
pub fn apply_4channel_gain_ramped(buffer: &mut [f32], start_gains: &[f32], end_gains: &[f32]) {
    apply_channel_gain_ramped(buffer, 4, start_gains, end_gains);
}

/// Apply six-channel gains to an interleaved buffer.
pub fn apply_6channel_gain(buffer: &mut [f32], gains: &[f32]) {
    apply_channel_gain(buffer, 6, gains);
}

/// Apply ramped six-channel gains to an interleaved buffer.
pub fn apply_6channel_gain_ramped(buffer: &mut [f32], start_gains: &[f32], end_gains: &[f32]) {
    apply_channel_gain_ramped(buffer, 6, start_gains, end_gains);
}

/// Apply eight-channel gains to an interleaved buffer.
pub fn apply_8channel_gain(buffer: &mut [f32], gains: &[f32]) {
    apply_channel_gain(buffer, 8, gains);
}

/// Apply ramped eight-channel gains to an interleaved buffer.
pub fn apply_8channel_gain_ramped(buffer: &mut [f32], start_gains: &[f32], end_gains: &[f32]) {
    apply_channel_gain_ramped(buffer, 8, start_gains, end_gains);
}

/// Upmix mono samples into a destination with the requested channel count.
fn mix_mono_to_channels(mono: &[f32], destination: &mut [f32], channels: usize, gains: &[f32]) {
    if channels == 0 || gains.len() < channels {
        return;
    }
    for (frame, sample) in mono.iter().enumerate() {
        for (channel, gain) in gains.iter().copied().enumerate().take(channels) {
            let index = frame * channels + channel;
            if let Some(output) = destination.get_mut(index) {
                *output = *sample * gain;
            }
        }
    }
}

/// Upmix mono samples with ramped gains into the requested channel count.
fn mix_mono_to_channels_ramped(
    mono: &[f32],
    destination: &mut [f32],
    channels: usize,
    start_gains: &[f32],
    end_gains: &[f32],
) {
    if channels == 0
        || mono.is_empty()
        || start_gains.len() < channels
        || end_gains.len() < channels
    {
        return;
    }
    let frames = mono.len();
    for (frame, sample) in mono.iter().enumerate() {
        let alpha = if frames > 1 {
            frame as f32 / (frames - 1) as f32
        } else {
            1.0
        };
        for channel in 0..channels {
            let gain = start_gains[channel] + (end_gains[channel] - start_gains[channel]) * alpha;
            let index = frame * channels + channel;
            if let Some(output) = destination.get_mut(index) {
                *output = *sample * gain;
            }
        }
    }
}

/// Upmix mono samples into two interleaved channels.
pub fn mix_mono_to_2channels_fast(mono: &[f32], destination: &mut [f32], gains: &[f32]) {
    mix_mono_to_channels(mono, destination, 2, gains);
}

/// Upmix mono samples into two interleaved channels with ramped gains.
pub fn mix_mono_to_2channels_fast_ramped(
    mono: &[f32],
    destination: &mut [f32],
    start_gains: &[f32],
    end_gains: &[f32],
) {
    mix_mono_to_channels_ramped(mono, destination, 2, start_gains, end_gains);
}

/// Upmix mono samples into four interleaved channels.
pub fn mix_mono_to_4channels_fast(mono: &[f32], destination: &mut [f32], gains: &[f32]) {
    mix_mono_to_channels(mono, destination, 4, gains);
}

/// Upmix mono samples into four interleaved channels with ramped gains.
pub fn mix_mono_to_4channels_fast_ramped(
    mono: &[f32],
    destination: &mut [f32],
    start_gains: &[f32],
    end_gains: &[f32],
) {
    mix_mono_to_channels_ramped(mono, destination, 4, start_gains, end_gains);
}

/// Upmix mono samples into six interleaved channels.
pub fn mix_mono_to_6channels_fast(mono: &[f32], destination: &mut [f32], gains: &[f32]) {
    mix_mono_to_channels(mono, destination, 6, gains);
}

/// Upmix mono samples into six interleaved channels with ramped gains.
pub fn mix_mono_to_6channels_fast_ramped(
    mono: &[f32],
    destination: &mut [f32],
    start_gains: &[f32],
    end_gains: &[f32],
) {
    mix_mono_to_channels_ramped(mono, destination, 6, start_gains, end_gains);
}

/// Upmix mono samples into eight interleaved channels.
pub fn mix_mono_to_8channels_fast(mono: &[f32], destination: &mut [f32], gains: &[f32]) {
    mix_mono_to_channels(mono, destination, 8, gains);
}

/// Upmix mono samples into eight interleaved channels with ramped gains.
pub fn mix_mono_to_8channels_fast_ramped(
    mono: &[f32],
    destination: &mut [f32],
    start_gains: &[f32],
    end_gains: &[f32],
) {
    mix_mono_to_channels_ramped(mono, destination, 8, start_gains, end_gains);
}

/// Mix a two-channel source into a destination using a `2 x destination_channels` gain matrix.
fn mix_channels(
    source: &[f32],
    destination: &mut [f32],
    destination_channels: usize,
    gains: &[f32],
) {
    let frames = source.len() / 2;
    for frame in 0..frames {
        let left = source[frame * 2];
        let right = source[frame * 2 + 1];
        for channel in 0..destination_channels {
            let gain_l = gains.get(channel).copied().unwrap_or(0.0);
            let gain_r = gains
                .get(destination_channels + channel)
                .copied()
                .unwrap_or(0.0);
            if let Some(output) = destination.get_mut(frame * destination_channels + channel) {
                *output = left * gain_l + right * gain_r;
            }
        }
    }
}

/// Mix a two-channel source into destination channels with per-frame linearly ramped gains.
fn mix_channels_ramped(
    source: &[f32],
    destination: &mut [f32],
    destination_channels: usize,
    start_gains: &[f32],
    end_gains: &[f32],
) {
    let required = 2 * destination_channels;
    if destination_channels == 0 || start_gains.len() < required || end_gains.len() < required {
        return;
    }
    let frames = source.len() / 2;
    for frame in 0..frames {
        let alpha = if frames > 1 {
            frame as f32 / (frames - 1) as f32
        } else {
            1.0
        };
        let left = source[frame * 2];
        let right = source[frame * 2 + 1];
        for channel in 0..destination_channels {
            let gain_l = start_gains[channel] + (end_gains[channel] - start_gains[channel]) * alpha;
            let idx_r = destination_channels + channel;
            let gain_r = start_gains[idx_r] + (end_gains[idx_r] - start_gains[idx_r]) * alpha;
            if let Some(output) = destination.get_mut(frame * destination_channels + channel) {
                *output = left * gain_l + right * gain_r;
            }
        }
    }
}

/// Mix a two-channel source into two interleaved channels.
pub fn mix_2channels_to_2channels_fast(source: &[f32], destination: &mut [f32], gains: &[f32]) {
    mix_channels(source, destination, 2, gains);
}

/// Mix a two-channel source into two interleaved channels with ramped gains.
pub fn mix_2channels_to_2channels_fast_ramped(
    source: &[f32],
    destination: &mut [f32],
    start_gains: &[f32],
    end_gains: &[f32],
) {
    mix_channels_ramped(source, destination, 2, start_gains, end_gains);
}

/// Mix a two-channel source into four interleaved channels.
pub fn mix_2channels_to_4channels_fast(source: &[f32], destination: &mut [f32], gains: &[f32]) {
    mix_channels(source, destination, 4, gains);
}

/// Mix a two-channel source into four interleaved channels with ramped gains.
pub fn mix_2channels_to_4channels_fast_ramped(
    source: &[f32],
    destination: &mut [f32],
    start_gains: &[f32],
    end_gains: &[f32],
) {
    mix_channels_ramped(source, destination, 4, start_gains, end_gains);
}

/// Mix a two-channel source into six interleaved channels.
pub fn mix_2channels_to_6channels_fast(source: &[f32], destination: &mut [f32], gains: &[f32]) {
    mix_channels(source, destination, 6, gains);
}

/// Mix a two-channel source into six interleaved channels with ramped gains.
pub fn mix_2channels_to_6channels_fast_ramped(
    source: &[f32],
    destination: &mut [f32],
    start_gains: &[f32],
    end_gains: &[f32],
) {
    mix_channels_ramped(source, destination, 6, start_gains, end_gains);
}

/// Mix a two-channel source into eight interleaved channels.
pub fn mix_2channels_to_8channels_fast(source: &[f32], destination: &mut [f32], gains: &[f32]) {
    mix_channels(source, destination, 8, gains);
}

/// Mix a two-channel source into eight interleaved channels with ramped gains.
pub fn mix_2channels_to_8channels_fast_ramped(
    source: &[f32],
    destination: &mut [f32],
    start_gains: &[f32],
    end_gains: &[f32],
) {
    mix_channels_ramped(source, destination, 8, start_gains, end_gains);
}

/// Downmix interleaved source channels through a gain matrix.
pub fn downmix_buffer(
    num_source_channels: usize,
    num_destination_channels: usize,
    source: &[f32],
    destination: &mut [f32],
    gains: &[f32],
) {
    if num_source_channels == 0
        || num_source_channels > 8
        || num_destination_channels == 0
        || num_destination_channels > 8
    {
        return;
    }
    let frames = source.len() / num_source_channels;
    for frame in 0..frames {
        for output_channel in 0..num_destination_channels {
            let mut value = 0.0;
            for input_channel in 0..num_source_channels {
                let gain_index = input_channel * num_destination_channels + output_channel;
                value += source[frame * num_source_channels + input_channel]
                    * gains.get(gain_index).copied().unwrap_or(0.0);
            }
            if let Some(output) =
                destination.get_mut(frame * num_destination_channels + output_channel)
            {
                *output = value;
            }
        }
    }
}

/// Downmix interleaved source channels while advancing the gain matrix per frame.
pub fn downmix_buffer_ramped(
    num_source_channels: usize,
    num_destination_channels: usize,
    source: &[f32],
    destination: &mut [f32],
    start_gains: &mut [f32],
    end_gains: &[f32],
) {
    if num_source_channels == 0
        || num_source_channels > 8
        || num_destination_channels == 0
        || num_destination_channels > 8
    {
        return;
    }
    let frames = source.len() / num_source_channels;
    if frames == 0 {
        return;
    }
    let mut gain_deltas = vec![0.0f32; num_source_channels * num_destination_channels];
    for output_channel in 0..num_destination_channels {
        for input_channel in 0..num_source_channels {
            let index = input_channel * num_destination_channels + output_channel;
            let start = start_gains.get(index).copied().unwrap_or(0.0);
            let end = end_gains.get(index).copied().unwrap_or(start);
            gain_deltas[index] = (end - start) / frames as f32;
        }
    }
    for frame in 0..frames {
        for output_channel in 0..num_destination_channels {
            let mut value = 0.0;
            for input_channel in 0..num_source_channels {
                let index = input_channel * num_destination_channels + output_channel;
                let gain = start_gains.get(index).copied().unwrap_or(0.0);
                value += source[frame * num_source_channels + input_channel] * gain;
                if let Some(start_gain) = start_gains.get_mut(index) {
                    *start_gain += gain_deltas[index];
                }
            }
            if let Some(output) =
                destination.get_mut(frame * num_destination_channels + output_channel)
            {
                *output = value;
            }
        }
    }
}

/// Downmix source channels and accumulate the result into an existing buffer.
pub fn downmix_and_sum_into_buffer(
    num_source_channels: usize,
    num_destination_channels: usize,
    source: &[f32],
    buffer_to_sum_to: &mut [f32],
    gains: &[f32],
) {
    if num_source_channels == 0
        || num_source_channels > 8
        || num_destination_channels == 0
        || num_destination_channels > 8
    {
        return;
    }
    let frames = source.len() / num_source_channels;
    for frame in 0..frames {
        for output_channel in 0..num_destination_channels {
            let mut value = 0.0;
            for input_channel in 0..num_source_channels {
                let index = input_channel * num_destination_channels + output_channel;
                value += source[frame * num_source_channels + input_channel]
                    * gains.get(index).copied().unwrap_or(0.0);
            }
            if let Some(output) =
                buffer_to_sum_to.get_mut(frame * num_destination_channels + output_channel)
            {
                *output += value;
            }
        }
    }
}

/// Interleave two equal-length mono buffers.
pub fn buffer_interleave_2channel_fast(first: &[f32], second: &[f32], output: &mut Vec<f32>) {
    output.clear();
    output.reserve(first.len() + second.len());
    for (left, right) in first.iter().zip(second) {
        output.push(*left);
        output.push(*right);
    }
}

/// Deinterleave a stereo buffer into two mono buffers.
pub fn buffer_deinterleave_2channel_fast(
    input: &[f32],
    first: &mut Vec<f32>,
    second: &mut Vec<f32>,
) {
    first.clear();
    second.clear();
    for frame in input.as_chunks::<2>().0 {
        first.push(frame[0]);
        second.push(frame[1]);
    }
}

/// Sum two interleaved channels into one mono buffer.
pub fn buffer_sum_2channel_to_mono_fast(input: &[f32], output: &mut Vec<f32>) {
    output.clear();
    for frame in input.as_chunks::<2>().0 {
        output.push(frame[0] + frame[1]);
    }
}
