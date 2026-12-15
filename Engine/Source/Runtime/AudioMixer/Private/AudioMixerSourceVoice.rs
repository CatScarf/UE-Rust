use crate::bus::FSendFilterSettings;
use crate::submix::EMixerSourceSubmixSendStage;
use std::collections::BTreeMap;

/// One submix send configured on a source voice.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FMixerSourceSubmixSend {
    pub submix_id: u32,
    pub send_level: f32,
    pub b_is_main_send: bool,
    pub submix_send_stage: EMixerSourceSubmixSendStage,
    pub filter: FSendFilterSettings,
}

/// Initialization parameters for a source voice.
#[derive(Clone, Debug, Default)]
pub struct FMixerSourceVoiceInitParams {
    pub source_id: i32,
    pub num_input_channels: usize,
    pub submix_sends: Vec<FMixerSourceSubmixSend>,
    pub audio_bus_id: Option<u32>,
    pub audio_bus_channels: u32,
    pub b_enable_bus_sends: bool,
    pub b_enable_base_submix: bool,
    pub b_enable_submix_sends: bool,
    pub b_has_attenuation_submix_sends: bool,
    pub source_bus_duration: f32,
    pub source_effect_chain_id: Option<u32>,
}

/// One audio bus send configured on a source voice.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FMixerSourceBusSend {
    pub send_type: crate::bus::EBusSendType,
    pub audio_bus_id: u32,
    pub send_level: f32,
}

/// CPU-side mixer source voice state.
#[derive(Clone, Debug)]
pub struct FMixerSourceVoice {
    pub source_id: i32,
    pub submix_sends: BTreeMap<u32, FMixerSourceSubmixSend>,
    pub bus_sends: Vec<FMixerSourceBusSend>,
    pub channel_map: Vec<f32>,
    pub b_stop_faded_out: bool,
    pub pitch: f32,
    pub volume: f32,
    pub distance_attenuation: f32,
    pub distance: f32,
    pub lpf_frequency: f32,
    pub hpf_frequency: f32,
    pub pitch_mod_base: f32,
    pub volume_mod_base: f32,
    pub lpf_frequency_mod_base: f32,
    pub hpf_frequency_mod_base: f32,
    pub b_is_playing: bool,
    pub b_is_paused: bool,
    pub b_is_active: bool,
    pub b_is_bus: bool,
    pub b_enable_bus_sends: bool,
    pub b_enable_base_submix: bool,
    pub b_enable_submix_sends: bool,
    pub b_has_attenuation_submix_sends: bool,
    pub num_input_channels: usize,
    pub num_frames_played: i64,
    pub envelope_value: f32,
    pub volume_modulation_value: f32,
    pub relative_render_cost: f32,
    pub b_using_hrtf_spatializer: bool,
    pub b_needs_speaker_map: bool,
    pub stop_fade_frames: i32,
}

impl Default for FMixerSourceVoice {
    /// Create a voice with cleared runtime state.
    fn default() -> Self {
        let mut voice = Self {
            source_id: -1,
            submix_sends: BTreeMap::new(),
            bus_sends: Vec::new(),
            channel_map: Vec::new(),
            b_stop_faded_out: false,
            pitch: -1.0,
            volume: -1.0,
            distance_attenuation: -1.0,
            distance: -1.0,
            lpf_frequency: -1.0,
            hpf_frequency: -1.0,
            pitch_mod_base: f32::MAX,
            volume_mod_base: f32::MAX,
            lpf_frequency_mod_base: f32::MAX,
            hpf_frequency_mod_base: f32::MAX,
            b_is_playing: false,
            b_is_paused: false,
            b_is_active: false,
            b_is_bus: false,
            b_enable_bus_sends: false,
            b_enable_base_submix: false,
            b_enable_submix_sends: false,
            b_has_attenuation_submix_sends: false,
            num_input_channels: 0,
            num_frames_played: 0,
            envelope_value: 0.0,
            volume_modulation_value: 0.0,
            relative_render_cost: 0.0,
            b_using_hrtf_spatializer: false,
            b_needs_speaker_map: false,
            stop_fade_frames: 0,
        };
        voice.reset();
        voice
    }
}

impl FMixerSourceVoice {
    /// Create a reset source voice.
    pub fn new() -> Self {
        Self::default()
    }

    /// Maximum stereo threshold used for spatializer defaults.
    const FLOAT_COMPARE_TOLERANCE: f32 = 1.0e-4;

    /// Reset the voice state and clear sends.
    pub fn reset(&mut self) {
        self.pitch = -1.0;
        self.volume = -1.0;
        self.distance_attenuation = -1.0;
        self.distance = -1.0;
        self.lpf_frequency = -1.0;
        self.hpf_frequency = -1.0;
        self.source_id = -1;
        self.b_is_playing = false;
        self.b_is_paused = false;
        self.b_is_active = false;
        self.b_is_bus = false;
        self.b_enable_bus_sends = false;
        self.b_enable_base_submix = false;
        self.b_enable_submix_sends = false;
        self.b_has_attenuation_submix_sends = false;
        self.b_stop_faded_out = false;
        self.pitch_mod_base = f32::MAX;
        self.volume_mod_base = f32::MAX;
        self.lpf_frequency_mod_base = f32::MAX;
        self.hpf_frequency_mod_base = f32::MAX;
        self.submix_sends.clear();
        self.bus_sends.clear();
        self.channel_map.clear();
        self.stop_fade_frames = 0;
    }

    /// Initialize the voice state from manager-provided parameters.
    pub fn init(&mut self, params: &FMixerSourceVoiceInitParams) -> bool {
        if params.source_id < 0 || params.num_input_channels == 0 {
            return false;
        }
        self.reset();
        self.source_id = params.source_id;
        self.num_input_channels = params.num_input_channels;
        self.b_enable_bus_sends = params.b_enable_bus_sends;
        self.b_enable_base_submix = params.b_enable_base_submix;
        self.b_enable_submix_sends = params.b_enable_submix_sends;
        self.b_has_attenuation_submix_sends = params.b_has_attenuation_submix_sends;
        self.b_is_bus = params.audio_bus_id.is_some();
        for send in &params.submix_sends {
            self.submix_sends.insert(send.submix_id, *send);
        }
        true
    }

    /// Release the voice and clear its identifiers.
    pub fn release(&mut self) {
        self.reset();
    }

    /// Set pitch and report whether the stored value changed.
    pub fn set_pitch(&mut self, pitch: f32) -> bool {
        if nearly_equal(self.pitch, pitch, Self::FLOAT_COMPARE_TOLERANCE) {
            return false;
        }
        self.pitch = pitch;
        true
    }

    /// Set volume and report whether the stored value changed.
    pub fn set_volume(&mut self, volume: f32) -> bool {
        if nearly_equal(self.volume, volume, Self::FLOAT_COMPARE_TOLERANCE) {
            return false;
        }
        self.volume = volume;
        true
    }

    /// Set distance attenuation and report whether the stored value changed.
    pub fn set_distance_attenuation(&mut self, attenuation: f32) -> bool {
        if nearly_equal(
            self.distance_attenuation,
            attenuation,
            Self::FLOAT_COMPARE_TOLERANCE,
        ) {
            return false;
        }
        self.distance_attenuation = attenuation;
        true
    }

    /// Set the low-pass frequency and report whether the stored value changed.
    pub fn set_lpf_frequency(&mut self, frequency: f32) -> bool {
        if nearly_equal(self.lpf_frequency, frequency, Self::FLOAT_COMPARE_TOLERANCE) {
            return false;
        }
        self.lpf_frequency = frequency;
        true
    }

    /// Set the high-pass frequency and report whether the stored value changed.
    pub fn set_hpf_frequency(&mut self, frequency: f32) -> bool {
        if nearly_equal(self.hpf_frequency, frequency, Self::FLOAT_COMPARE_TOLERANCE) {
            return false;
        }
        self.hpf_frequency = frequency;
        true
    }

    /// Set the pitch modulation base value.
    pub fn set_mod_pitch(&mut self, pitch: f32) -> bool {
        if nearly_equal(self.pitch_mod_base, pitch, Self::FLOAT_COMPARE_TOLERANCE) {
            return false;
        }
        self.pitch_mod_base = pitch;
        true
    }

    /// Set the volume modulation base value.
    pub fn set_mod_volume(&mut self, volume: f32) -> bool {
        if nearly_equal(self.volume_mod_base, volume, Self::FLOAT_COMPARE_TOLERANCE) {
            return false;
        }
        self.volume_mod_base = volume;
        true
    }

    /// Set the low-pass modulation base frequency.
    pub fn set_mod_lpf_frequency(&mut self, frequency: f32) -> bool {
        if nearly_equal(
            self.lpf_frequency_mod_base,
            frequency,
            Self::FLOAT_COMPARE_TOLERANCE,
        ) {
            return false;
        }
        self.lpf_frequency_mod_base = frequency;
        true
    }

    /// Set the high-pass modulation base frequency.
    pub fn set_mod_hpf_frequency(&mut self, frequency: f32) -> bool {
        if nearly_equal(
            self.hpf_frequency_mod_base,
            frequency,
            Self::FLOAT_COMPARE_TOLERANCE,
        ) {
            return false;
        }
        self.hpf_frequency_mod_base = frequency;
        true
    }

    /// Set the voice channel map.
    pub fn set_channel_map(&mut self, num_input_channels: usize, channel_map: &[f32]) {
        self.num_input_channels = num_input_channels;
        self.channel_map = channel_map.to_vec();
    }

    /// Start playback and mark the voice active.
    pub fn play(&mut self) {
        self.b_is_playing = true;
        self.b_is_paused = false;
        self.b_is_active = true;
    }

    /// Pause playback without clearing the playing flag.
    pub fn pause(&mut self) {
        self.b_is_paused = true;
        self.b_is_active = false;
    }

    /// Stop playback immediately.
    pub fn stop(&mut self) {
        self.b_is_playing = false;
        self.b_is_paused = false;
        self.b_is_active = false;
        self.b_stop_faded_out = true;
    }

    /// Request a faded stop over a frame count.
    pub fn stop_fade(&mut self, num_frames: i32) {
        self.b_is_paused = false;
        self.stop_fade_frames = num_frames;
    }

    /// Return the source identifier.
    pub fn get_source_id(&self) -> i32 {
        self.source_id
    }

    /// Return the distance attenuation.
    pub fn get_distance_attenuation(&self) -> f32 {
        self.distance_attenuation
    }

    /// Return the distance from the closest listener.
    pub fn get_distance(&self) -> f32 {
        self.distance
    }

    /// Return whether the voice is playing.
    pub fn is_playing(&self) -> bool {
        self.b_is_playing
    }

    /// Return whether the voice is paused.
    pub fn is_paused(&self) -> bool {
        self.b_is_paused
    }

    /// Return whether the voice is active.
    pub fn is_active(&self) -> bool {
        self.b_is_active
    }

    /// Return whether the voice has faded out.
    pub fn is_stop_faded_out(&self) -> bool {
        self.b_stop_faded_out
    }

    /// Return whether the voice needs a speaker map update.
    pub fn needs_speaker_map(&self) -> bool {
        self.b_needs_speaker_map
    }

    /// Return whether the voice uses the HRTF spatializer.
    pub fn is_using_hrtf_spatializer(&self, default_value: bool) -> bool {
        if self.source_id != -1 {
            self.b_using_hrtf_spatializer
        } else {
            default_value
        }
    }

    /// Return the number of frames played.
    pub fn get_num_frames_played(&self) -> i64 {
        self.num_frames_played
    }

    /// Return the envelope value.
    pub fn get_envelope_value(&self) -> f32 {
        self.envelope_value
    }

    /// Return the volume modulation value.
    pub fn get_volume_modulation_value(&self) -> f32 {
        self.volume_modulation_value
    }

    /// Return the relative render cost.
    pub fn get_relative_render_cost(&self) -> f32 {
        self.relative_render_cost
    }

    /// Set submix send parameters for one submix.
    pub fn set_submix_send_info(&mut self, send: FMixerSourceSubmixSend) {
        if self.b_enable_submix_sends || send.submix_id == 0 {
            self.submix_sends.insert(send.submix_id, send);
        }
    }

    /// Clear a submix send.
    pub fn clear_submix_send_info(&mut self, submix_id: u32) {
        self.submix_sends.remove(&submix_id);
    }

    /// Enable or disable output to source buses only.
    pub fn set_output_to_bus_only(&mut self, output_to_bus_only: bool) {
        if output_to_bus_only {
            self.b_enable_bus_sends = true;
        }
        self.b_enable_base_submix = !output_to_bus_only;
        self.b_enable_submix_sends = !output_to_bus_only;
    }

    /// Set send enablement flags.
    pub fn set_enablement(
        &mut self,
        enable_bus_send_routing: bool,
        enable_main_submix_output: bool,
        enable_submix_send_routing: bool,
    ) {
        self.b_enable_bus_sends = enable_bus_send_routing;
        self.b_enable_base_submix = enable_main_submix_output;
        self.b_enable_submix_sends = enable_submix_send_routing;
    }

    /// Set one audio bus send level.
    pub fn set_audio_bus_send_info(
        &mut self,
        send_type: crate::bus::EBusSendType,
        audio_bus_id: u32,
        send_level: f32,
    ) {
        let level = if self.b_enable_bus_sends {
            send_level
        } else {
            0.0
        };
        if let Some(existing) = self
            .bus_sends
            .iter_mut()
            .find(|send| send.send_type == send_type && send.audio_bus_id == audio_bus_id)
        {
            existing.send_level = level;
        } else {
            self.bus_sends.push(FMixerSourceBusSend {
                send_type,
                audio_bus_id,
                send_level: level,
            });
        }
    }

    /// Clear one audio bus send.
    pub fn clear_audio_bus_send_info(
        &mut self,
        send_type: crate::bus::EBusSendType,
        audio_bus_id: u32,
    ) {
        self.bus_sends
            .retain(|send| send.send_type != send_type || send.audio_bus_id != audio_bus_id);
    }

    /// Return whether the voice renders into any submix.
    pub fn is_rendering_to_submixes(&self) -> bool {
        self.b_enable_base_submix
            || self.b_enable_submix_sends
            || self.b_has_attenuation_submix_sends
    }
}

/// Compare two floats within a tolerance.
fn nearly_equal(left: f32, right: f32, tolerance: f32) -> bool {
    (left - right).abs() <= tolerance
}
