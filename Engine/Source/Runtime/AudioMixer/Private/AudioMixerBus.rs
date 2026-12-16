use signal_processing::float_array_math;
use signal_processing::interpolated_one_pole::{FInterpolatedHPF, FInterpolatedLPF};
use signal_processing::multithreaded_patching::{
    FPatchInput, FPatchMixer, FPatchOutputStrongPtr, FPatchSplitter,
};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU32, Ordering};

const MAX_AUDIO_BUS_CHANNELS: usize = 8;
static NEXT_AUDIO_BUS_INSTANCE_ID: AtomicU32 = AtomicU32::new(0);

/// Send stage used to select which source buffer feeds an audio bus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EBusSendType {
    PreEffect,
    PostEffect,
    PostAttenuation,
}

impl EBusSendType {
    /// Return the send type represented by a dense index.
    pub fn from_index(index: usize) -> Self {
        match index {
            0 => Self::PreEffect,
            1 => Self::PostEffect,
            _ => Self::PostAttenuation,
        }
    }
}

/// Unique runtime identifier for an audio bus instance.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FAudioBusKey {
    pub object_id: u32,
    pub instance_id: u32,
}

impl FAudioBusKey {
    /// Create a bus key tied to a UObject identifier.
    pub fn with_object_id(object_id: u32) -> Self {
        Self {
            object_id,
            instance_id: u32::MAX,
        }
    }

    /// Create a bus key with an explicit instance identifier.
    pub fn with_instance_id(object_id: u32, instance_id: u32) -> Self {
        Self {
            object_id,
            instance_id,
        }
    }

    /// Whether either identifier is valid.
    pub fn is_valid(&self) -> bool {
        self.object_id != u32::MAX || self.instance_id != u32::MAX
    }
}

impl Default for FAudioBusKey {
    /// Allocate a new unique instance identifier.
    fn default() -> Self {
        Self {
            object_id: u32::MAX,
            instance_id: NEXT_AUDIO_BUS_INSTANCE_ID.fetch_add(1, Ordering::Relaxed),
        }
    }
}

/// Filters applied to a single bus send.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FSendFilterSettings {
    pub b_enable_lpf: bool,
    pub b_enable_hpf: bool,
    pub lpf_cutoff: f32,
    pub hpf_cutoff: f32,
}

impl Default for FSendFilterSettings {
    /// Disable both filters and restore the default cutoffs.
    fn default() -> Self {
        Self {
            b_enable_lpf: false,
            b_enable_hpf: false,
            lpf_cutoff: 20000.0,
            hpf_cutoff: 20.0,
        }
    }
}

impl FSendFilterSettings {
    /// Create filter settings with explicit enable flags and cutoffs.
    pub fn new(b_enable_lpf: bool, b_enable_hpf: bool, lpf_cutoff: f32, hpf_cutoff: f32) -> Self {
        Self {
            b_enable_lpf,
            b_enable_hpf,
            lpf_cutoff,
            hpf_cutoff,
        }
    }

    /// Whether either filter is enabled.
    pub fn is_filtering(&self) -> bool {
        self.b_enable_lpf || self.b_enable_hpf
    }

    /// Whether another setting differs in an enabled filter parameter.
    pub fn has_changed(&self, other: &Self) -> bool {
        self.b_enable_lpf != other.b_enable_lpf
            || self.b_enable_hpf != other.b_enable_hpf
            || (self.b_enable_lpf && (self.lpf_cutoff - other.lpf_cutoff).abs() > f32::EPSILON)
            || (self.b_enable_hpf && (self.hpf_cutoff - other.hpf_cutoff).abs() > f32::EPSILON)
    }
}

/// One source send registered on an audio bus.
pub struct FAudioBusSend {
    pub source_id: i32,
    pub wave_instance_play_order: u32,
    pub send_level: f32,
    pub filter: FSendFilterSettings,
    pub lpf: FInterpolatedLPF,
    pub hpf: FInterpolatedHPF,
}

impl Default for FAudioBusSend {
    /// Create an unconfigured source send.
    fn default() -> Self {
        Self {
            source_id: -1,
            wave_instance_play_order: u32::MAX,
            send_level: 0.0,
            filter: FSendFilterSettings::default(),
            lpf: FInterpolatedLPF::new(),
            hpf: FInterpolatedHPF::new(),
        }
    }
}

impl FAudioBusSend {
    /// Initialize the per-send filters for a sample rate and channel count.
    pub fn init_filters(&mut self, sample_rate: f32, num_channels: usize) {
        let num_channels = num_channels.max(1);
        self.lpf.init(sample_rate, num_channels);
        self.hpf.init(sample_rate, num_channels);
        if self.filter.b_enable_lpf {
            self.lpf
                .start_frequency_interpolation(self.filter.lpf_cutoff, 1);
        }
        if self.filter.b_enable_hpf {
            self.hpf
                .start_frequency_interpolation(self.filter.hpf_cutoff, 1);
        }
    }
}

/// Read access to source audio required while mixing an audio bus.
pub trait FMixerAudioBusSourceProvider {
    /// Return the source buffer for a send stage.
    fn get_source_buffer(&self, source_id: i32, send_type: EBusSendType) -> Option<&[f32]>;

    /// Return the interleaved channel count of a source buffer.
    fn get_source_num_channels(&self, source_id: i32) -> usize;
}

/// Apply the enabled per-send filters in place.
fn apply_send_filters(send: &mut FAudioBusSend, buffer: &mut [f32], num_frames: usize) {
    let num_samples = buffer.len();
    if send.filter.b_enable_lpf {
        send.lpf
            .start_frequency_interpolation(send.filter.lpf_cutoff, num_frames as i32);
        send.lpf.process_buffer_in_place(buffer, num_samples);
        send.lpf.stop_frequency_interpolation();
    }
    if send.filter.b_enable_hpf {
        send.hpf
            .start_frequency_interpolation(send.filter.hpf_cutoff, num_frames as i32);
        send.hpf.process_buffer_in_place(buffer, num_samples);
        send.hpf.stop_frequency_interpolation();
    }
}

/// A mixer audio bus that accumulates source sends into a double-buffered block.
pub struct FMixerAudioBus {
    instance_ids: BTreeMap<i32, u32>,
    audio_bus_sends: [Vec<FAudioBusSend>; 3],
    mixed_source_data: [Vec<f32>; 2],
    filter_scratch_buffer: Vec<f32>,
    patch_mixer: FPatchMixer,
    patch_splitter: FPatchSplitter,
    current_buffer_index: usize,
    num_channels: usize,
    num_frames: usize,
    bus_key: FAudioBusKey,
    is_automatic: bool,
}

impl FMixerAudioBus {
    /// Create an audio bus with an initial output channel and frame count.
    pub fn new(
        is_automatic: bool,
        num_channels: usize,
        bus_key: FAudioBusKey,
        num_frames: usize,
    ) -> Self {
        let num_channels = num_channels.clamp(1, MAX_AUDIO_BUS_CHANNELS);
        let num_samples = num_channels * num_frames;
        Self {
            instance_ids: BTreeMap::new(),
            audio_bus_sends: std::array::from_fn(|_| Vec::new()),
            mixed_source_data: [vec![0.0; num_samples], vec![0.0; num_samples]],
            filter_scratch_buffer: Vec::new(),
            patch_mixer: FPatchMixer::new(),
            patch_splitter: FPatchSplitter::new(),
            current_buffer_index: 1,
            num_channels,
            num_frames,
            bus_key,
            is_automatic,
        }
    }

    /// Attach a patch input whose pushed samples are mixed into this bus.
    pub fn add_new_patch_input(&self, patch_input: &FPatchInput) {
        self.patch_mixer.add_new_input_handle(patch_input);
    }

    /// Detach a previously registered patch input from this bus.
    pub fn remove_patch_input(&self, patch_input: &FPatchInput) {
        self.patch_mixer.remove_patch(patch_input);
    }

    /// Attach a patch output that receives mixed audio from this bus.
    pub fn add_new_patch_output(&self, patch_output: &FPatchOutputStrongPtr) {
        self.patch_splitter.add_new_patch_handle(patch_output);
    }

    /// Return the number of patch inputs mixed by this bus.
    pub fn get_num_patch_inputs(&self) -> i32 {
        self.patch_mixer.num()
    }

    /// Return the number of patch outputs fed by this bus.
    pub fn get_num_patch_outputs(&self) -> i32 {
        self.patch_splitter.num()
    }

    /// Return whether this bus was created automatically.
    pub fn is_automatic(&self) -> bool {
        self.is_automatic
    }

    /// Return the unique key of this bus.
    pub fn get_bus_key(&self) -> FAudioBusKey {
        self.bus_key
    }

    /// Return the number of audio channels produced by this bus.
    pub fn get_num_channels(&self) -> usize {
        self.num_channels
    }

    /// Return the number of frames in the current block.
    pub fn get_num_frames(&self) -> usize {
        self.num_frames
    }

    /// Return the number of registered source instances.
    pub fn get_num_instance_ids(&self) -> usize {
        self.instance_ids.len()
    }

    /// Return whether any source still references this bus.
    pub fn has_source_references(&self) -> bool {
        self.audio_bus_sends.iter().any(|sends| !sends.is_empty()) || !self.instance_ids.is_empty()
    }

    /// Change the output channel count and reset the mix buffers.
    pub fn set_num_output_channels(&mut self, num_channels: usize) {
        self.num_channels = num_channels.clamp(1, MAX_AUDIO_BUS_CHANNELS);
        let num_samples = self.num_channels * self.num_frames;
        for data in &mut self.mixed_source_data {
            data.clear();
            data.resize(num_samples, 0.0);
        }
    }

    /// Set the block frame count and resize both mix buffers.
    pub fn set_num_frames(&mut self, num_frames: usize) {
        if self.num_frames == num_frames {
            return;
        }
        self.num_frames = num_frames;
        let num_samples = self.num_channels * self.num_frames;
        for data in &mut self.mixed_source_data {
            data.clear();
            data.resize(num_samples, 0.0);
        }
    }

    /// Register a source bus instance that references this bus.
    pub fn add_instance_id(
        &mut self,
        source_id: i32,
        wave_instance_play_order: u32,
        _num_output_channels: usize,
    ) {
        self.instance_ids
            .insert(source_id, wave_instance_play_order);
    }

    /// Remove a source bus instance and report whether an automatic bus is now orphaned.
    pub fn remove_instance_id(&mut self, source_id: i32, _wave_instance_play_order: u32) -> bool {
        self.instance_ids.remove(&source_id);
        self.is_automatic && !self.has_source_references()
    }

    /// Add or update a source send with deduplication by source identifier.
    pub fn add_send(&mut self, send_type: EBusSendType, send: FAudioBusSend) {
        let sends = &mut self.audio_bus_sends[send_type as usize];
        for existing in sends.iter_mut() {
            if existing.source_id == send.source_id {
                existing.send_level = send.send_level;
                if send.filter.b_enable_lpf {
                    existing.filter.lpf_cutoff = send.filter.lpf_cutoff;
                    if !existing.filter.b_enable_lpf {
                        existing.lpf = send.lpf;
                    }
                }
                if send.filter.b_enable_hpf {
                    existing.filter.hpf_cutoff = send.filter.hpf_cutoff;
                    if !existing.filter.b_enable_hpf {
                        existing.hpf = send.hpf;
                    }
                }
                existing.filter.b_enable_lpf = send.filter.b_enable_lpf;
                existing.filter.b_enable_hpf = send.filter.b_enable_hpf;
                return;
            }
        }
        sends.push(send);
    }

    /// Remove a source send and report whether an automatic bus is now orphaned.
    pub fn remove_send(&mut self, send_type: EBusSendType, source_id: i32) -> bool {
        let sends = &mut self.audio_bus_sends[send_type as usize];
        for index in (0..sends.len()).rev() {
            if sends[index].source_id == source_id {
                sends.swap_remove(index);
                break;
            }
        }
        self.is_automatic && !self.has_source_references()
    }

    /// Flip the current and previous output buffers.
    pub fn update(&mut self) {
        self.current_buffer_index = 1 - self.current_buffer_index;
    }

    /// Mix all registered sends into the current output buffer.
    pub fn mix_buffer(&mut self, provider: &dyn FMixerAudioBusSourceProvider) {
        if self.num_frames == 0 || self.num_channels == 0 {
            return;
        }
        let num_samples = self.num_frames * self.num_channels;
        let mut bus_data = std::mem::take(&mut self.mixed_source_data[self.current_buffer_index]);
        bus_data.clear();
        bus_data.resize(num_samples, 0.0);
        let _ = self
            .patch_mixer
            .pop_audio(&mut bus_data, num_samples as i32, false);
        for send_type_index in 0..3 {
            let send_type = EBusSendType::from_index(send_type_index);
            for send in &mut self.audio_bus_sends[send_type_index] {
                let Some(source) = provider.get_source_buffer(send.source_id, send_type) else {
                    continue;
                };
                let source_channels = provider.get_source_num_channels(send.source_id);
                let source_samples = source_channels * self.num_frames;
                if source_channels == 0 || source.len() < source_samples {
                    continue;
                }
                if source_channels == self.num_channels {
                    if send.filter.is_filtering() {
                        self.filter_scratch_buffer.resize(source_samples, 0.0);
                        float_array_math::array_filter_and_mix_in(
                            &source[..source_samples],
                            &mut bus_data,
                            send.send_level,
                            self.num_channels,
                            send.filter.b_enable_lpf,
                            send.filter.lpf_cutoff,
                            send.filter.b_enable_hpf,
                            send.filter.hpf_cutoff,
                            &mut send.lpf,
                            &mut send.hpf,
                            &mut self.filter_scratch_buffer,
                        );
                    } else {
                        float_array_math::array_mix_in(
                            &source[..source_samples],
                            &mut bus_data,
                            send.send_level,
                        );
                    }
                } else if send.filter.is_filtering() {
                    let mut filtered = source[..source_samples].to_vec();
                    apply_send_filters(send, &mut filtered, self.num_frames);
                    crate::submix::mix_source_into_buffer(
                        &filtered,
                        source_channels,
                        self.num_channels,
                        send.send_level,
                        self.num_frames,
                        &mut bus_data,
                    );
                } else {
                    crate::submix::mix_source_into_buffer(
                        &source[..source_samples],
                        source_channels,
                        self.num_channels,
                        send.send_level,
                        self.num_frames,
                        &mut bus_data,
                    );
                }
            }
        }
        let _ = self
            .patch_splitter
            .push_audio(Some(&bus_data), num_samples as i32);
        self.mixed_source_data[self.current_buffer_index] = bus_data;
    }

    /// Return the current output buffer.
    pub fn get_current_bus_buffer(&self) -> &[f32] {
        &self.mixed_source_data[self.current_buffer_index]
    }

    /// Return the previous output buffer.
    pub fn get_previous_bus_buffer(&self) -> &[f32] {
        &self.mixed_source_data[1 - self.current_buffer_index]
    }
}
