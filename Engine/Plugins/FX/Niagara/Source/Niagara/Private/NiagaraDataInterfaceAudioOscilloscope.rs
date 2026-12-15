use crate::vector_vm::FVectorVMExternalFunctionContext;

/// Sample an interleaved audio buffer at a normalized position.
pub fn sample_interleaved_audio_buffer(
    samples: &[f32],
    channel_count: i32,
    frame_count: i32,
    channel_index: i32,
    position: f32,
) -> f32 {
    if channel_count <= 0 || frame_count <= 0 || channel_index < 0 || channel_index >= channel_count
    {
        return 0.0;
    }
    let frame_index = position.clamp(0.0, 1.0) * (frame_count - 1) as f32;
    let lower_index = frame_index.floor().max(0.0) as i32;
    let upper_index = (lower_index + 1).min(frame_count - 1);
    let fraction = frame_index - lower_index as f32;
    let lower_value = samples
        .get((lower_index * channel_count + channel_index) as usize)
        .copied()
        .unwrap_or(0.0);
    let upper_value = samples
        .get((upper_index * channel_count + channel_index) as usize)
        .copied()
        .unwrap_or(0.0);
    lower_value + (upper_value - lower_value) * fraction
}

/// CPU oscilloscope state consumed by the audio oscilloscope VM functions.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNDIAudioOscilloscopeInstanceData {
    pub channel_count: i32,
    pub channel_resolution: i32,
    pub data: Vec<f32>,
}

impl FNDIAudioOscilloscopeInstanceData {
    /// Allocate an empty interleaved audio buffer for the supplied layout.
    pub fn new(channel_count: i32, channel_resolution: i32) -> Self {
        let sample_count =
            (channel_count.max(0) as usize).saturating_mul(channel_resolution.max(0) as usize);
        Self {
            channel_count,
            channel_resolution,
            data: vec![0.0; sample_count],
        }
    }
}

/// Data interface exposing recently sampled audio waveform data to Niagara.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FNiagaraDataInterfaceAudioOscilloscope {
    pub resolution: i32,
    pub scope_in_milliseconds: f32,
}

impl Default for FNiagaraDataInterfaceAudioOscilloscope {
    /// Initialize the interface with the engine oscilloscope defaults.
    fn default() -> Self {
        Self {
            resolution: 512,
            scope_in_milliseconds: 20.0,
        }
    }
}

impl FNiagaraDataInterfaceAudioOscilloscope {
    /// Create the interface with the engine oscilloscope defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// Execute the SampleAudioBuffer VM function over the instance registers.
    pub fn sample_audio(
        &self,
        instance_data: &FNDIAudioOscilloscopeInstanceData,
        context: &mut FVectorVMExternalFunctionContext,
    ) {
        let normalized_position = context.get_next_register();
        let channel = context.get_next_register();
        let out_amplitude = context.get_next_register();
        let num_instances = context.get_num_instances();
        if instance_data.channel_count > 0 && instance_data.channel_resolution > 0 {
            for instance_index in 0..num_instances {
                let position = normalized_position.get_f32(instance_index);
                let channel_index = (channel.get_u32(instance_index) as i32)
                    .clamp(0, instance_data.channel_count - 1);
                let amplitude = sample_interleaved_audio_buffer(
                    &instance_data.data,
                    instance_data.channel_count,
                    instance_data.channel_resolution,
                    channel_index,
                    position,
                );
                out_amplitude.set_f32(instance_index, amplitude);
            }
        } else {
            for instance_index in 0..num_instances {
                out_amplitude.set_f32(instance_index, 0.0);
            }
        }
    }

    /// Execute the GetAudioBufferNumChannels VM function over the registers.
    pub fn get_num_channels(
        &self,
        instance_data: &FNDIAudioOscilloscopeInstanceData,
        context: &mut FVectorVMExternalFunctionContext,
    ) {
        let out_channel = context.get_next_register();
        let channel_count = instance_data.channel_count.max(0) as u32;
        for instance_index in 0..context.get_num_instances() {
            out_channel.set_u32(instance_index, channel_count);
        }
    }

    /// Copy the interface settings into another oscilloscope interface.
    pub fn copy_to(&self, destination: &mut Self) {
        destination.resolution = self.resolution;
        destination.scope_in_milliseconds = self.scope_in_milliseconds;
    }

    /// Return whether two oscilloscope configurations are identical.
    pub fn equals(&self, other: &Self) -> bool {
        self.resolution == other.resolution
            && self.scope_in_milliseconds == other.scope_in_milliseconds
    }
}
