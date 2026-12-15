use crate::channel_map;
use crate::multichannel_buffer;

/// Parameters for creating a deinterleave and channel-format converter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FConvertDeinterleaveParams {
    pub num_input_channels: i32,
    pub num_output_channels: i32,
    pub mono_upmix_method: channel_map::EChannelMapMonoUpmixMethod,
}

impl Default for FConvertDeinterleaveParams {
    /// Create default parameters with equal-power mono upmix.
    fn default() -> Self {
        Self {
            num_input_channels: 0,
            num_output_channels: 0,
            mono_upmix_method: channel_map::EChannelMapMonoUpmixMethod::EqualPower,
        }
    }
}

/// Interface that converts interleaved audio into deinterleaved output channels.
pub trait IConvertDeinterleave {
    /// Deinterleave and convert the input samples into output channels.
    fn process_audio(
        &self,
        in_samples: &[f32],
        out_multi_channel_audio: &mut multichannel_buffer::FMultichannelBuffer,
    );
}

/// Deinterleave and channel-format converter built from a 2D channel map.
pub struct FConvertDeinterleave {
    num_input_channels: usize,
    num_output_channels: usize,
    channel_gains: Vec<f32>,
}

impl FConvertDeinterleave {
    /// Create a converter when both channel counts are supported.
    pub fn new(in_params: &FConvertDeinterleaveParams) -> Option<Self> {
        if !(1..=8).contains(&in_params.num_input_channels)
            || !(1..=8).contains(&in_params.num_output_channels)
        {
            return None;
        }
        let map_params = channel_map::FChannelMapParams {
            num_input_channels: in_params.num_input_channels,
            num_output_channels: in_params.num_output_channels,
            order: channel_map::EChannelMapOrder::InputMajorOrder,
            mono_upmix_method: in_params.mono_upmix_method,
            b_is_center_channel_only: false,
        };
        let mut channel_gains = Vec::new();
        if !channel_map::create_2d_channel_map(&map_params, &mut channel_gains) {
            return None;
        }
        let expected = in_params.num_input_channels * in_params.num_output_channels;
        if channel_gains.len() != expected as usize {
            return None;
        }
        Some(Self {
            num_input_channels: in_params.num_input_channels as usize,
            num_output_channels: in_params.num_output_channels as usize,
            channel_gains,
        })
    }

    /// Return the channel gain for one output and input channel pair.
    fn get_channel_gain(&self, output_channel: usize, input_channel: usize) -> f32 {
        self.channel_gains
            .get(output_channel * self.num_input_channels + input_channel)
            .copied()
            .unwrap_or(0.0)
    }
}

impl IConvertDeinterleave for FConvertDeinterleave {
    /// Deinterleave and convert the input samples into output channels.
    fn process_audio(
        &self,
        in_samples: &[f32],
        out_multi_channel_audio: &mut multichannel_buffer::FMultichannelBuffer,
    ) {
        assert_eq!(
            in_samples.len() % self.num_input_channels,
            0,
            "Input sample buffer contains partial audio frame"
        );
        let num_frames = in_samples.len() / self.num_input_channels;
        assert_eq!(
            multichannel_buffer::get_multichannel_buffer_num_frames(out_multi_channel_audio),
            num_frames as i32,
            "Audio buffer frame count mismatch"
        );
        assert_eq!(
            out_multi_channel_audio.len(),
            self.num_output_channels,
            "Output audio buffer not initialized to expected channel count"
        );
        if self.num_input_channels == 1 {
            for (out_channel, output) in out_multi_channel_audio.iter_mut().enumerate() {
                let gain = self.get_channel_gain(out_channel, 0);
                if gain == 1.0 {
                    output[..num_frames].copy_from_slice(&in_samples[..num_frames]);
                } else if gain != 0.0 {
                    for (destination, source) in
                        output.iter_mut().take(num_frames).zip(in_samples.iter())
                    {
                        *destination = *source * gain;
                    }
                } else {
                    output[..num_frames].fill(0.0);
                }
            }
            return;
        }
        for frame in 0..num_frames {
            let frame_start = frame * self.num_input_channels;
            for out_channel in 0..self.num_output_channels {
                let mut value = 0.0f32;
                for in_channel in 0..self.num_input_channels {
                    let input = in_samples
                        .get(frame_start + in_channel)
                        .copied()
                        .unwrap_or(0.0);
                    value += input * self.get_channel_gain(out_channel, in_channel);
                }
                if let Some(destination) = out_multi_channel_audio
                    .get_mut(out_channel)
                    .and_then(|channel| channel.get_mut(frame))
                {
                    *destination = value;
                }
            }
        }
    }
}

/// Create a converter when the requested channel counts are supported.
pub fn create_convert_deinterleave(
    in_params: &FConvertDeinterleaveParams,
) -> Option<Box<dyn IConvertDeinterleave>> {
    FConvertDeinterleave::new(in_params)
        .map(|converter| Box::new(converter) as Box<dyn IConvertDeinterleave>)
}
