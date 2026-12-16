use crate::bus::FSendFilterSettings;
use crate::channel_maps::EMonoChannelUpmixMethod;
use crate::mixer_device::FMixerDevice;
use crate::submix::EMixerSourceSubmixSendStage;
use signal_processing::buffer_vector_operations;
use signal_processing::float_array_math;
use signal_processing::interpolated_one_pole::{FInterpolatedHPF, FInterpolatedLPF};

pub const AUDIO_MIXER_MAX_OUTPUT_CHANNELS: usize = 8;

/// Spatialization inputs consumed by the source submix output buffer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FSpatializationParams {
    pub listener_orientation: [f32; 4],
    pub emitter_world_rotation: [f32; 4],
    pub emitter_position: [f32; 3],
    pub left_channel_position: [f32; 3],
    pub right_channel_position: [f32; 3],
    pub distance: f32,
}

impl Default for FSpatializationParams {
    /// Initialize identity spatialization parameters.
    fn default() -> Self {
        Self {
            listener_orientation: [0.0, 0.0, 0.0, 1.0],
            emitter_world_rotation: [0.0, 0.0, 0.0, 1.0],
            emitter_position: [0.0; 3],
            left_channel_position: [0.0; 3],
            right_channel_position: [0.0; 3],
            distance: 0.0,
        }
    }
}

/// Initialization settings used when resetting a source submix output buffer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FMixerSourceSubmixOutputBufferSettings {
    pub num_source_channels: usize,
    pub num_output_channels: usize,
    pub b_is_3d: bool,
    pub b_is_vorbis: bool,
    pub b_is_soundfield: bool,
}

/// Convert Unreal Cartesian coordinates to left-handed spherical `(azimuth, elevation, radius)`.
pub fn convert_cartesian_to_spherical(in_vector: [f32; 3]) -> (f32, f32, f32) {
    let in_x = -in_vector[2];
    let in_y = in_vector[0];
    let in_z = -in_vector[1];
    let elevation = in_y.atan2(in_x);
    let azimuth = (in_x * in_x + in_y * in_y).sqrt().atan2(in_z);
    let radius =
        (in_vector[0] * in_vector[0] + in_vector[1] * in_vector[1] + in_vector[2] * in_vector[2])
            .sqrt();
    (azimuth, elevation, radius)
}

#[derive(Clone, Copy, Debug)]
struct FSourceChannelMap {
    channel_start_gains: [f32; AUDIO_MIXER_MAX_OUTPUT_CHANNELS * AUDIO_MIXER_MAX_OUTPUT_CHANNELS],
    channel_destination_gains:
        [f32; AUDIO_MIXER_MAX_OUTPUT_CHANNELS * AUDIO_MIXER_MAX_OUTPUT_CHANNELS],
    num_gains: usize,
    b_is_init: bool,
}

impl FSourceChannelMap {
    /// Allocate a zeroed channel gain matrix for the requested channel counts.
    fn new(in_channels: usize, out_channels: usize) -> Self {
        let mut map = Self {
            channel_start_gains: [0.0; 64],
            channel_destination_gains: [0.0; 64],
            num_gains: 0,
            b_is_init: false,
        };
        map.reset(in_channels, out_channels);
        map
    }

    /// Clear both start and destination gain matrices for a new channel layout.
    fn reset(&mut self, in_channels: usize, out_channels: usize) {
        self.num_gains = in_channels.saturating_mul(out_channels).min(64);
        self.channel_start_gains[..self.num_gains].fill(0.0);
        self.channel_destination_gains[..self.num_gains].fill(0.0);
        self.b_is_init = false;
    }

    /// Latch destination gains into start gains after completing a block ramp.
    fn copy_destination_to_start(&mut self) {
        self.channel_start_gains[..self.num_gains]
            .copy_from_slice(&self.channel_destination_gains[..self.num_gains]);
    }

    /// Update destination gains, snapping start gains on the initial assignment.
    fn set_channel_map(&mut self, in_gains: &[f32]) {
        let count = self.num_gains.min(in_gains.len());
        self.channel_destination_gains[..self.num_gains].fill(0.0);
        self.channel_destination_gains[..count].copy_from_slice(&in_gains[..count]);
        if !self.b_is_init {
            self.channel_start_gains[..self.num_gains].fill(0.0);
            self.channel_start_gains[..count].copy_from_slice(&in_gains[..count]);
            self.b_is_init = true;
        }
    }
}

/// Converts source audio to device channel output and mixes into submix buffers.
#[derive(Clone, Debug)]
pub struct FMixerSourceSubmixOutputBuffer {
    reverb_plugin_output_buffer: Vec<f32>,
    pre_attenuation_source_buffer: Option<Vec<f32>>,
    post_attenuation_source_buffer: Option<Vec<f32>>,
    source_channel_map: FSourceChannelMap,
    pre_attenuation_output_buffer: Vec<f32>,
    post_attenuation_output_buffer: Vec<f32>,
    num_source_channels: usize,
    num_frames: usize,
    num_output_channels: usize,
    b_is_initial_downmix: bool,
    b_is_3d: bool,
    b_is_vorbis: bool,
    listener_rotation: [f32; 4],
    sound_source_rotation: [f32; 4],
}

impl FMixerSourceSubmixOutputBuffer {
    /// Allocate pre- and post-attenuation output buffers for the requested layout.
    pub fn new(num_source_channels: usize, num_output_channels: usize, num_frames: usize) -> Self {
        let out_samples = num_frames * num_output_channels;
        Self {
            reverb_plugin_output_buffer: Vec::new(),
            pre_attenuation_source_buffer: None,
            post_attenuation_source_buffer: None,
            source_channel_map: FSourceChannelMap::new(num_source_channels, num_output_channels),
            pre_attenuation_output_buffer: vec![0.0; out_samples],
            post_attenuation_output_buffer: vec![0.0; out_samples],
            num_source_channels,
            num_frames,
            num_output_channels,
            b_is_initial_downmix: true,
            b_is_3d: false,
            b_is_vorbis: false,
            listener_rotation: [0.0, 0.0, 0.0, 1.0],
            sound_source_rotation: [0.0, 0.0, 0.0, 1.0],
        }
    }

    /// Reset the output buffer state for a new source configuration.
    pub fn reset(&mut self, settings: &FMixerSourceSubmixOutputBufferSettings) {
        self.b_is_3d = settings.b_is_3d;
        self.b_is_vorbis = settings.b_is_vorbis;
        self.num_output_channels = settings.num_output_channels;
        self.num_source_channels = settings.num_source_channels;
        self.source_channel_map
            .reset(self.num_source_channels, self.num_output_channels);
        let out_samples = self.num_frames * self.num_output_channels;
        self.pre_attenuation_output_buffer.clear();
        self.pre_attenuation_output_buffer.resize(out_samples, 0.0);
        self.post_attenuation_output_buffer.clear();
        self.post_attenuation_output_buffer.resize(out_samples, 0.0);
        self.pre_attenuation_source_buffer = None;
        self.post_attenuation_source_buffer = None;
        self.b_is_initial_downmix = true;
    }

    /// Reconfigure the block frame count while preserving current settings.
    pub fn set_num_frames(&mut self, num_frames: usize) {
        if self.num_frames == num_frames {
            return;
        }
        self.num_frames = num_frames;
        let out_samples = self.num_frames * self.num_output_channels;
        self.pre_attenuation_output_buffer.resize(out_samples, 0.0);
        self.post_attenuation_output_buffer.resize(out_samples, 0.0);
    }

    /// Update the output channel count and resize output scratch buffers.
    pub fn set_num_output_channels(&mut self, num_output_channels: usize) {
        self.num_output_channels = num_output_channels;
        self.source_channel_map
            .reset(self.num_source_channels, self.num_output_channels);
        let out_samples = self.num_frames * self.num_output_channels;
        self.pre_attenuation_output_buffer.clear();
        self.pre_attenuation_output_buffer.resize(out_samples, 0.0);
        self.post_attenuation_output_buffer.clear();
        self.post_attenuation_output_buffer.resize(out_samples, 0.0);
    }

    /// Return the configured source channel count.
    pub fn get_num_source_channels(&self) -> usize {
        self.num_source_channels
    }

    /// Return the configured output channel count.
    pub fn get_num_output_channels(&self) -> usize {
        self.num_output_channels
    }

    /// Return whether this buffer ramps channel gains as a 3D source.
    pub fn is_3d(&self) -> bool {
        self.b_is_3d
    }

    /// Apply a gain matrix, falling back to zero (3D) or the 2D speaker map on mismatch.
    pub fn set_channel_map(&mut self, in_channel_map: &[f32], fallback_2d_map: &[f32]) -> bool {
        let expected = self.source_channel_map.num_gains;
        if in_channel_map.len() == expected {
            self.source_channel_map.set_channel_map(in_channel_map);
            return false;
        }
        if self.b_is_3d {
            let zeroed = vec![0.0f32; expected];
            self.source_channel_map.set_channel_map(&zeroed);
            return true;
        }
        self.source_channel_map.set_channel_map(fallback_2d_map);
        false
    }

    /// Apply a gain matrix using the device 2D channel map builder when resizing.
    pub fn set_channel_map_with_device(
        &mut self,
        in_channel_map: &[f32],
        b_is_center_channel_only: bool,
        mono_upmix_method: EMonoChannelUpmixMethod,
    ) -> bool {
        let expected = self.source_channel_map.num_gains;
        if in_channel_map.len() == expected || self.b_is_3d {
            return self.set_channel_map(in_channel_map, &[]);
        }
        let mut fallback = Vec::new();
        FMixerDevice::get_2d_channel_map_static(
            self.b_is_vorbis,
            self.num_source_channels as i32,
            self.num_output_channels as i32,
            b_is_center_channel_only,
            mono_upmix_method,
            &mut fallback,
        );
        self.set_channel_map(in_channel_map, &fallback)
    }

    /// Set the pre-distance-attenuation source sample buffer.
    pub fn set_pre_attenuation_source_buffer(&mut self, source: Option<&[f32]>) {
        self.pre_attenuation_source_buffer = source.map(|slice| slice.to_vec());
    }

    /// Set the post-distance-attenuation source sample buffer.
    pub fn set_post_attenuation_source_buffer(&mut self, source: Option<&[f32]>) {
        self.post_attenuation_source_buffer = source.map(|slice| slice.to_vec());
    }

    /// Store reverb plugin output samples associated with this source.
    pub fn copy_reverb_plugin_output_data(&mut self, audio_buffer: &[f32]) {
        self.reverb_plugin_output_buffer.clear();
        self.reverb_plugin_output_buffer
            .extend_from_slice(audio_buffer);
    }

    /// Return stored reverb plugin output samples.
    pub fn get_reverb_plugin_output_data(&self) -> &[f32] {
        &self.reverb_plugin_output_buffer
    }

    /// Return the pre-attenuation mixed output buffer.
    pub fn get_pre_attenuation_output_buffer(&self) -> &[f32] {
        &self.pre_attenuation_output_buffer
    }

    /// Return the post-attenuation mixed output buffer.
    pub fn get_post_attenuation_output_buffer(&self) -> &[f32] {
        &self.post_attenuation_output_buffer
    }

    /// Return the start gains slice active in the channel map.
    pub fn get_start_gains(&self) -> &[f32] {
        &self.source_channel_map.channel_start_gains[..self.source_channel_map.num_gains]
    }

    /// Return the destination gains slice active in the channel map.
    pub fn get_destination_gains(&self) -> &[f32] {
        &self.source_channel_map.channel_destination_gains[..self.source_channel_map.num_gains]
    }

    /// Return the cached listener orientation quaternion.
    pub fn get_listener_rotation(&self) -> [f32; 4] {
        self.listener_rotation
    }

    /// Downmix or upmix pre- and post-attenuation buffers to output channels.
    pub fn compute_output(&mut self, spat_params: &FSpatializationParams) {
        if self.pre_attenuation_source_buffer.is_none()
            && self.post_attenuation_source_buffer.is_none()
        {
            return;
        }
        self.listener_rotation = spat_params.listener_orientation;
        self.sound_source_rotation = spat_params.emitter_world_rotation;
        if self.b_is_3d && !self.b_is_initial_downmix {
            self.compute_output_3d();
        } else {
            self.compute_output_2d();
            self.b_is_initial_downmix = false;
        }
    }

    /// Mix this source's output buffer into a destination submix buffer.
    pub fn mix_output(
        &self,
        send_level: f32,
        stage: EMixerSourceSubmixSendStage,
        out_mixed_buffer: &mut [f32],
    ) {
        let src = self.select_stage_buffer(stage);
        let len = src.len().min(out_mixed_buffer.len());
        float_array_math::array_mix_in(&src[..len], &mut out_mixed_buffer[..len], send_level);
    }

    /// Filter and mix this source's output buffer into a destination submix buffer.
    #[allow(clippy::too_many_arguments)]
    pub fn mix_output_filtered(
        &self,
        send_level: f32,
        stage: EMixerSourceSubmixSendStage,
        filter: &FSendFilterSettings,
        lpf: &mut FInterpolatedLPF,
        hpf: &mut FInterpolatedHPF,
        scratch_buffer: &mut [f32],
        out_mixed_buffer: &mut [f32],
    ) {
        let src = self.select_stage_buffer(stage);
        let len = src.len().min(out_mixed_buffer.len());
        float_array_math::array_filter_and_mix_in(
            &src[..len],
            &mut out_mixed_buffer[..len],
            send_level,
            self.num_output_channels.max(1),
            filter.b_enable_lpf,
            filter.lpf_cutoff,
            filter.b_enable_hpf,
            filter.hpf_cutoff,
            lpf,
            hpf,
            scratch_buffer,
        );
    }

    /// Return the pre- or post-attenuation output slice for a submix send stage.
    fn select_stage_buffer(&self, stage: EMixerSourceSubmixSendStage) -> &[f32] {
        match stage {
            EMixerSourceSubmixSendStage::PostDistanceAttenuation => {
                &self.post_attenuation_output_buffer
            }
            EMixerSourceSubmixSendStage::PreDistanceAttenuation => {
                &self.pre_attenuation_output_buffer
            }
        }
    }

    /// Compute 3D ramped output for both pre- and post-attenuation stages.
    fn compute_output_3d(&mut self) {
        if let Some(pre) = self.pre_attenuation_source_buffer.as_deref() {
            mix_buffer_ramped(
                self.num_source_channels,
                self.num_output_channels,
                pre,
                &mut self.pre_attenuation_output_buffer,
                &self.source_channel_map,
            );
        }
        if let Some(post) = self.post_attenuation_source_buffer.as_deref() {
            mix_buffer_ramped(
                self.num_source_channels,
                self.num_output_channels,
                post,
                &mut self.post_attenuation_output_buffer,
                &self.source_channel_map,
            );
        }
        self.source_channel_map.copy_destination_to_start();
    }

    /// Compute 2D constant-gain output for both pre- and post-attenuation stages.
    fn compute_output_2d(&mut self) {
        if let Some(pre) = self.pre_attenuation_source_buffer.as_deref() {
            mix_buffer_constant(
                self.num_source_channels,
                self.num_output_channels,
                pre,
                &mut self.pre_attenuation_output_buffer,
                &self.source_channel_map.channel_destination_gains
                    [..self.source_channel_map.num_gains],
            );
        }
        if let Some(post) = self.post_attenuation_source_buffer.as_deref() {
            mix_buffer_constant(
                self.num_source_channels,
                self.num_output_channels,
                post,
                &mut self.post_attenuation_output_buffer,
                &self.source_channel_map.channel_destination_gains
                    [..self.source_channel_map.num_gains],
            );
        }
    }
}

/// Mix source channels with constant gains using UE fast channel paths when available.
fn mix_buffer_constant(
    num_source_channels: usize,
    num_output_channels: usize,
    source: &[f32],
    destination: &mut [f32],
    gains: &[f32],
) {
    if num_source_channels == 1 {
        match num_output_channels {
            8 => buffer_vector_operations::mix_mono_to_8channels_fast(source, destination, gains),
            6 => buffer_vector_operations::mix_mono_to_6channels_fast(source, destination, gains),
            4 => buffer_vector_operations::mix_mono_to_4channels_fast(source, destination, gains),
            2 => buffer_vector_operations::mix_mono_to_2channels_fast(source, destination, gains),
            _ => buffer_vector_operations::downmix_buffer(
                1,
                num_output_channels,
                source,
                destination,
                gains,
            ),
        }
    } else if num_source_channels == 2 {
        match num_output_channels {
            8 => buffer_vector_operations::mix_2channels_to_8channels_fast(
                source,
                destination,
                gains,
            ),
            6 => buffer_vector_operations::mix_2channels_to_6channels_fast(
                source,
                destination,
                gains,
            ),
            4 => buffer_vector_operations::mix_2channels_to_4channels_fast(
                source,
                destination,
                gains,
            ),
            2 => buffer_vector_operations::mix_2channels_to_2channels_fast(
                source,
                destination,
                gains,
            ),
            _ => buffer_vector_operations::downmix_buffer(
                2,
                num_output_channels,
                source,
                destination,
                gains,
            ),
        }
    } else {
        buffer_vector_operations::downmix_buffer(
            num_source_channels,
            num_output_channels,
            source,
            destination,
            gains,
        );
    }
}

/// Mix source channels while linearly ramping from start gains to destination gains.
fn mix_buffer_ramped(
    num_source_channels: usize,
    num_output_channels: usize,
    source: &[f32],
    destination: &mut [f32],
    map: &FSourceChannelMap,
) {
    let start = &map.channel_start_gains[..map.num_gains];
    let dest = &map.channel_destination_gains[..map.num_gains];
    if num_source_channels == 1 {
        match num_output_channels {
            8 => buffer_vector_operations::mix_mono_to_8channels_fast_ramped(
                source,
                destination,
                start,
                dest,
            ),
            6 => buffer_vector_operations::mix_mono_to_6channels_fast_ramped(
                source,
                destination,
                start,
                dest,
            ),
            4 => buffer_vector_operations::mix_mono_to_4channels_fast_ramped(
                source,
                destination,
                start,
                dest,
            ),
            2 => buffer_vector_operations::mix_mono_to_2channels_fast_ramped(
                source,
                destination,
                start,
                dest,
            ),
            _ => {
                let mut start_scratch = map.channel_start_gains;
                buffer_vector_operations::downmix_buffer_ramped(
                    1,
                    num_output_channels,
                    source,
                    destination,
                    &mut start_scratch[..map.num_gains],
                    dest,
                );
            }
        }
    } else if num_source_channels == 2 {
        match num_output_channels {
            8 => buffer_vector_operations::mix_2channels_to_8channels_fast_ramped(
                source,
                destination,
                start,
                dest,
            ),
            6 => buffer_vector_operations::mix_2channels_to_6channels_fast_ramped(
                source,
                destination,
                start,
                dest,
            ),
            4 => buffer_vector_operations::mix_2channels_to_4channels_fast_ramped(
                source,
                destination,
                start,
                dest,
            ),
            2 => buffer_vector_operations::mix_2channels_to_2channels_fast_ramped(
                source,
                destination,
                start,
                dest,
            ),
            _ => {
                let mut start_scratch = map.channel_start_gains;
                buffer_vector_operations::downmix_buffer_ramped(
                    2,
                    num_output_channels,
                    source,
                    destination,
                    &mut start_scratch[..map.num_gains],
                    dest,
                );
            }
        }
    } else {
        let mut start_scratch = map.channel_start_gains;
        buffer_vector_operations::downmix_buffer_ramped(
            num_source_channels,
            num_output_channels,
            source,
            destination,
            &mut start_scratch[..map.num_gains],
            dest,
        );
    }
}
