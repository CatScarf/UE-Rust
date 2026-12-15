use crate::vector_vm::FVectorVMExternalFunctionContext;

/// Sample a planar audio spectrum buffer at a normalized position.
pub fn sample_planar_audio_buffer(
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
    let channel_offset = channel_index * frame_count;
    let lower_value = samples
        .get((channel_offset + lower_index) as usize)
        .copied()
        .unwrap_or(0.0);
    let upper_value = samples
        .get((channel_offset + upper_index) as usize)
        .copied()
        .unwrap_or(0.0);
    lower_value + (upper_value - lower_value) * fraction
}

/// CPU spectrum state consumed by the audio spectrum VM functions.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNDIAudioSpectrumInstanceData {
    pub channel_count: i32,
    pub channel_resolution: i32,
    pub data: Vec<f32>,
}

impl FNDIAudioSpectrumInstanceData {
    /// Allocate an empty planar spectrum buffer for the supplied layout.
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

/// Data interface exposing recently sampled audio spectrum data to Niagara.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FNiagaraDataInterfaceAudioSpectrum {
    pub resolution: i32,
    pub minimum_frequency: f32,
    pub maximum_frequency: f32,
    pub noise_floor_db: f32,
}

impl Default for FNiagaraDataInterfaceAudioSpectrum {
    /// Initialize the interface with the engine spectrum defaults.
    fn default() -> Self {
        Self {
            resolution: 512,
            minimum_frequency: 55.0,
            maximum_frequency: 10000.0,
            noise_floor_db: -60.0,
        }
    }
}

impl FNiagaraDataInterfaceAudioSpectrum {
    /// Create the interface with the engine spectrum defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// Execute the AudioSpectrum VM function over the instance data registers.
    pub fn get_spectrum_value(
        &self,
        instance_data: &FNDIAudioSpectrumInstanceData,
        context: &mut FVectorVMExternalFunctionContext,
    ) {
        let normalized_position = context.get_next_register();
        let channel = context.get_next_register();
        let out_value = context.get_next_register();
        let num_instances = context.get_num_instances();
        if instance_data.channel_count > 0 && instance_data.channel_resolution > 0 {
            for instance_index in 0..num_instances {
                let position = normalized_position.get_f32(instance_index);
                let channel_index = (channel.get_u32(instance_index) as i32)
                    .clamp(0, instance_data.channel_count - 1);
                let value = sample_planar_audio_buffer(
                    &instance_data.data,
                    instance_data.channel_count,
                    instance_data.channel_resolution,
                    channel_index,
                    position,
                );
                out_value.set_f32(instance_index, value);
            }
        } else {
            for instance_index in 0..num_instances {
                out_value.set_f32(instance_index, 0.0);
            }
        }
    }

    /// Execute the GetNumChannels VM function over the instance data registers.
    pub fn get_num_channels(
        &self,
        instance_data: &FNDIAudioSpectrumInstanceData,
        context: &mut FVectorVMExternalFunctionContext,
    ) {
        let out_channel = context.get_next_register();
        let channel_count = instance_data.channel_count.max(0) as u32;
        for instance_index in 0..context.get_num_instances() {
            out_channel.set_u32(instance_index, channel_count);
        }
    }

    /// Copy the interface settings into another spectrum interface.
    pub fn copy_to(&self, destination: &mut Self) {
        destination.resolution = self.resolution;
        destination.minimum_frequency = self.minimum_frequency;
        destination.maximum_frequency = self.maximum_frequency;
        destination.noise_floor_db = self.noise_floor_db;
    }

    /// Return whether two audio spectrum configurations are identical.
    pub fn equals(&self, other: &Self) -> bool {
        self.resolution == other.resolution
            && self.minimum_frequency == other.minimum_frequency
            && self.maximum_frequency == other.maximum_frequency
            && self.noise_floor_db == other.noise_floor_db
    }
}
