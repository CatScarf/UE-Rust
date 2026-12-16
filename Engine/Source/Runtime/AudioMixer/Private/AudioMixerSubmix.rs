use crate::bus::FAudioBusKey;
use signal_processing::float_array_math;
use signal_processing::multithreaded_patching::FPatchInput;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, Weak};

const MIN_VOLUME_DECIBELS: f32 = -96.0;
const ALMOST_EQUAL_TOLERANCE: f32 = 1.0e-4;
const ALMOST_ZERO_TOLERANCE: f32 = 1.0e-8;

/// Base type for audio effect parameters.
#[derive(Clone, Debug, PartialEq)]
pub enum FAudioEffectParameters {
    Reverb(FAudioReverbEffect),
    Eq(FAudioEQEffect),
    Radio(FAudioRadioEffect),
}

/// Parameters for the default reverb effect.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FAudioReverbEffect {
    pub time: f64,
    pub volume: f32,
    pub density: f32,
    pub diffusion: f32,
    pub gain: f32,
    pub gain_hf: f32,
    pub decay_time: f32,
    pub decay_hf_ratio: f32,
    pub reflections_gain: f32,
    pub reflections_delay: f32,
    pub late_gain: f32,
    pub late_delay: f32,
    pub air_absorption_gain_hf: f32,
    pub room_rolloff_factor: f32,
    pub bypass_early_reflections: bool,
    pub bypass_late_reflections: bool,
}

impl Default for FAudioReverbEffect {
    /// Initialize the reverb defaults from the engine effect parameters.
    fn default() -> Self {
        Self {
            time: 0.0,
            volume: 1.0,
            density: 1.0,
            diffusion: 1.0,
            gain: 0.32,
            gain_hf: 0.89,
            decay_time: 1.49,
            decay_hf_ratio: 0.83,
            reflections_gain: 0.05,
            reflections_delay: 0.007,
            late_gain: 1.26,
            late_delay: 0.011,
            air_absorption_gain_hf: 0.994,
            room_rolloff_factor: 0.0,
            bypass_early_reflections: false,
            bypass_late_reflections: false,
        }
    }
}

/// Parameters for the default four-band EQ effect.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FAudioEQEffect {
    pub root_time: f64,
    pub frequency_center: [f32; 4],
    pub gain: [f32; 4],
    pub bandwidth: [f32; 4],
}

impl Default for FAudioEQEffect {
    /// Initialize the EQ defaults from the engine effect parameters.
    fn default() -> Self {
        Self {
            root_time: 0.0,
            frequency_center: [600.0, 1000.0, 2000.0, 10000.0],
            gain: [1.0; 4],
            bandwidth: [1.0; 4],
        }
    }
}

/// Parameters for the deprecated radio effect.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FAudioRadioEffect;

/// Audio supplied to a submix effect for one render block.
pub struct FSoundEffectSubmixInputData {
    pub num_frames: usize,
    pub num_channels: usize,
    pub num_device_channels: usize,
    pub audio_clock: f64,
    pub audio_buffer: Vec<f32>,
}

/// Audio produced by a submix effect for one render block.
pub struct FSoundEffectSubmixOutputData {
    pub audio_buffer: Vec<f32>,
    pub num_channels: usize,
}

/// Shared pointer to a submix effect instance.
pub type FSoundEffectSubmixPtr = Arc<Mutex<dyn FSoundEffectSubmix + 'static>>;

/// Interface implemented by submix effect instances.
pub trait FSoundEffectSubmix: Send {
    /// Return the preset identifier used to deduplicate effects.
    fn get_parent_preset_id(&self) -> u32 {
        0
    }

    /// Update the effect with game-thread parameters.
    fn set_parameters(&mut self, _parameters: &FAudioEffectParameters) -> bool {
        false
    }

    /// Whether the effect accepts default reverb parameters.
    fn supports_default_reverb(&self) -> bool {
        false
    }

    /// Whether the effect accepts default EQ parameters.
    fn supports_default_eq(&self) -> bool {
        false
    }

    /// Optionally request a different input channel count.
    fn get_desired_input_channel_count_override(&self) -> Option<usize> {
        None
    }

    /// Amount of dry input mixed into the effect output.
    fn get_dry_level(&self) -> f32 {
        0.0
    }

    /// Process one block of interleaved audio into the output buffer.
    fn on_process_audio(
        &mut self,
        in_data: &FSoundEffectSubmixInputData,
        out_data: &mut FSoundEffectSubmixOutputData,
    );

    /// Process audio and report whether the effect produced usable output.
    fn process_audio(
        &mut self,
        in_data: &mut FSoundEffectSubmixInputData,
        out_data: &mut FSoundEffectSubmixOutputData,
    ) -> bool {
        self.on_process_audio(in_data, out_data);
        true
    }
}

/// Linear parameter that interpolates over a duration.
#[derive(Clone, Copy, Debug)]
struct FDynamicParameter {
    current_value: f32,
    start_value: f32,
    delta_value: f32,
    current_time_sec: f32,
    duration_sec: f32,
    target_value: f32,
}

impl FDynamicParameter {
    /// Create a parameter at a fixed value.
    fn new(value: f32) -> Self {
        Self {
            current_value: value,
            start_value: value,
            delta_value: 0.0,
            current_time_sec: 0.0,
            duration_sec: 0.0,
            target_value: value,
        }
    }

    /// Set a new target value and a fade duration.
    fn set(&mut self, value: f32, duration: f32) {
        if self.target_value != value || self.duration_sec != duration {
            self.target_value = value;
            if duration > 0.0 {
                self.delta_value = value - self.current_value;
                self.start_value = self.current_value;
                self.duration_sec = duration;
                self.current_time_sec = 0.0;
            } else {
                self.start_value = value;
                self.delta_value = 0.0;
                self.duration_sec = 0.0;
                self.current_value = value;
            }
        }
    }

    /// Advance the interpolation by a delta time.
    fn update(&mut self, delta_time: f32) {
        if delta_time <= 0.0 {
            return;
        }
        if self.duration_sec > 0.0 {
            let time_fraction = self.current_time_sec / self.duration_sec;
            if time_fraction < 1.0 {
                self.current_value = self.delta_value * time_fraction + self.start_value;
            } else {
                self.current_value = self.start_value + self.delta_value;
                self.duration_sec = 0.0;
            }
            self.current_time_sec += delta_time;
        }
    }

    /// Whether the parameter reached its target.
    fn is_done(&self) -> bool {
        self.current_time_sec >= self.duration_sec
    }

    /// Return the current value.
    fn get_value(&self) -> f32 {
        self.current_value
    }
}

/// Stage at which a source sends audio to a submix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EMixerSourceSubmixSendStage {
    PostDistanceAttenuation,
    PreDistanceAttenuation,
}

/// Per-source send settings stored on a submix.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FSubmixVoiceData {
    pub send_level: f32,
    pub submix_send_stage: EMixerSourceSubmixSendStage,
}

impl Default for FSubmixVoiceData {
    /// Default to a full post-attenuation send.
    fn default() -> Self {
        Self {
            send_level: 1.0,
            submix_send_stage: EMixerSourceSubmixSendStage::PostDistanceAttenuation,
        }
    }
}

/// One entry in a submix effect chain with its crossfade volume.
struct FSubmixEffectFadeInfo {
    effect_chain: Vec<Option<FSoundEffectSubmixPtr>>,
    fade_volume: FDynamicParameter,
    is_current_chain: bool,
    is_base_effect: bool,
    is_override: bool,
}

impl FSubmixEffectFadeInfo {
    /// Create an empty effect chain.
    fn new() -> Self {
        Self {
            effect_chain: Vec::new(),
            fade_volume: FDynamicParameter::new(1.0),
            is_current_chain: false,
            is_base_effect: false,
            is_override: false,
        }
    }
}

/// Callback that gives a submix access to source and bus audio.
pub trait FSubmixSourceMixer {
    /// Mix one source send into a submix input buffer.
    fn mix_output_buffers(
        &mut self,
        source_id: i32,
        num_output_channels: usize,
        send: FSubmixVoiceData,
        submix_id: u32,
        filter_scratch_buffer: &mut [f32],
        out_wet_buffer: &mut [f32],
    );
}

/// Convert a decibel value to linear gain.
fn convert_to_linear(db: f32) -> f32 {
    10.0f32.powf(db / 20.0)
}

/// Lock a submix without propagating a poisoned mutex.
pub(crate) fn lock_submix(submix: &Arc<Mutex<FMixerSubmix>>) -> MutexGuard<'_, FMixerSubmix> {
    submix.lock().unwrap_or_else(|error| error.into_inner())
}

/// Lock a submix effect without propagating a poisoned mutex.
pub(crate) fn lock_effect(
    effect: &FSoundEffectSubmixPtr,
) -> MutexGuard<'_, dyn FSoundEffectSubmix + 'static> {
    effect.lock().unwrap_or_else(|error| error.into_inner())
}

/// Test whether two values are equal within the audio mixer tolerance.
fn nearly_equal(left: f32, right: f32) -> bool {
    (left - right).abs() <= ALMOST_EQUAL_TOLERANCE
}

/// Test whether a value is zero within the audio mixer tolerance.
fn nearly_zero(value: f32) -> bool {
    value.abs() <= ALMOST_ZERO_TOLERANCE
}

/// Mix a source buffer into a target channel layout.
pub fn mix_source_into_buffer(
    source: &[f32],
    source_channels: usize,
    target_channels: usize,
    gain: f32,
    frames: usize,
    out: &mut [f32],
) {
    if source_channels == 0 || target_channels == 0 || frames == 0 {
        return;
    }
    if source_channels == target_channels {
        let num_samples = frames * target_channels;
        float_array_math::array_mix_in(&source[..num_samples], &mut out[..num_samples], gain);
        return;
    }
    if target_channels == 1 {
        let scale = gain / (source_channels as f32).sqrt();
        for frame in 0..frames {
            let mut sum = 0.0f32;
            for channel in 0..source_channels {
                sum += source[frame * source_channels + channel];
            }
            out[frame] += sum * scale;
        }
        return;
    }
    if source_channels == 1 {
        let scale = gain / (target_channels as f32).sqrt();
        for frame in 0..frames {
            let value = source[frame] * scale;
            for channel in 0..target_channels {
                out[frame * target_channels + channel] += value;
            }
        }
        return;
    }
    let channels = source_channels.min(target_channels);
    for frame in 0..frames {
        for channel in 0..channels {
            out[frame * target_channels + channel] +=
                source[frame * source_channels + channel] * gain;
        }
    }
}

/// Convert interleaved audio to another channel count.
fn convert_channels(input: &[f32], in_channels: usize, out_channels: usize) -> Vec<f32> {
    let frames = input.len().checked_div(in_channels).unwrap_or(0);
    let mut output = vec![0.0f32; frames * out_channels];
    mix_source_into_buffer(input, in_channels, out_channels, 1.0, frames, &mut output);
    output
}

/// Process an effect chain and write its final output.
fn generate_effect_chain_audio(
    input_data: &mut FSoundEffectSubmixInputData,
    in_audio: &[f32],
    effect_chain: &[Option<FSoundEffectSubmixPtr>],
    out_buffer: &mut [f32],
    num_channels: usize,
) -> bool {
    if num_channels == 0 {
        return false;
    }
    let mut scratch = in_audio.to_vec();
    let mut processed = false;
    for effect in effect_chain {
        let Some(effect) = effect else {
            continue;
        };
        let override_channels = lock_effect(effect).get_desired_input_channel_count_override();
        let input_channels = override_channels.unwrap_or(num_channels);
        input_data.num_channels = input_channels;
        input_data.audio_buffer = convert_channels(&scratch, num_channels, input_channels);
        let mut output_data = FSoundEffectSubmixOutputData {
            audio_buffer: vec![0.0f32; in_audio.len()],
            num_channels,
        };
        let did_process = lock_effect(effect).process_audio(input_data, &mut output_data);
        if !did_process {
            continue;
        }
        let dry_level = lock_effect(effect).get_dry_level();
        if dry_level > 0.0 {
            float_array_math::array_mix_in(&scratch, &mut output_data.audio_buffer, dry_level);
        }
        scratch.copy_from_slice(&output_data.audio_buffer);
        out_buffer.copy_from_slice(&output_data.audio_buffer);
        processed = true;
    }
    processed
}

/// A node in the submix graph that mixes children, sources and effects.
pub struct FMixerSubmix {
    id: u32,
    name: String,
    parent_submix: Weak<Mutex<FMixerSubmix>>,
    child_submixes: BTreeMap<u32, Weak<Mutex<FMixerSubmix>>>,
    mixer_source_ids: BTreeMap<i32, FSubmixVoiceData>,
    audio_buses: BTreeMap<FAudioBusKey, FPatchInput>,
    effect_chains: Vec<FSubmixEffectFadeInfo>,
    effect_chain_output_buffer: Vec<f32>,
    submix_chain_mix_buffer: Vec<f32>,
    input_buffer: Vec<f32>,
    filter_scratch_buffer: Vec<f32>,
    dry_channel_buffer: Vec<f32>,
    num_channels: usize,
    num_samples: usize,
    current_output_volume: f32,
    target_output_volume: f32,
    current_wet_level: f32,
    target_wet_level: f32,
    current_dry_level: f32,
    target_dry_level: f32,
    volume_mod_base_db: f32,
    dry_mod_base_db: f32,
    wet_mod_base_db: f32,
    volume_modifier: f32,
    dry_level_modifier: f32,
    wet_level_modifier: f32,
    num_submix_effects: usize,
    background_muted: bool,
}

impl FMixerSubmix {
    /// Create a submix with the requested output channel count.
    pub fn new(id: u32, name: String, num_channels: usize) -> Self {
        Self {
            id,
            name,
            parent_submix: Weak::new(),
            child_submixes: BTreeMap::new(),
            mixer_source_ids: BTreeMap::new(),
            audio_buses: BTreeMap::new(),
            effect_chains: Vec::new(),
            effect_chain_output_buffer: Vec::new(),
            submix_chain_mix_buffer: Vec::new(),
            input_buffer: Vec::new(),
            filter_scratch_buffer: Vec::new(),
            dry_channel_buffer: Vec::new(),
            num_channels,
            num_samples: 0,
            current_output_volume: 1.0,
            target_output_volume: 1.0,
            current_wet_level: 1.0,
            target_wet_level: 1.0,
            current_dry_level: 0.0,
            target_dry_level: 0.0,
            volume_mod_base_db: 0.0,
            dry_mod_base_db: MIN_VOLUME_DECIBELS,
            wet_mod_base_db: 0.0,
            volume_modifier: 1.0,
            dry_level_modifier: 1.0,
            wet_level_modifier: 1.0,
            num_submix_effects: 0,
            background_muted: false,
        }
    }

    /// Return the unique submix identifier.
    pub fn get_id(&self) -> u32 {
        self.id
    }

    /// Return the submix display name.
    pub fn get_name(&self) -> &str {
        &self.name
    }

    /// Return the submix output channel count.
    pub fn get_submix_channels(&self) -> usize {
        self.num_channels
    }

    /// Return the number of source voices sending to this submix.
    pub fn get_num_source_voices(&self) -> usize {
        self.mixer_source_ids.len()
    }

    /// Return the number of active effects in this submix.
    pub fn get_num_effects(&self) -> usize {
        self.num_submix_effects
    }

    /// Return the number of entries in the current effect chain.
    pub fn get_size_of_submix_chain(&self) -> usize {
        for info in &self.effect_chains {
            if info.is_current_chain {
                return info.effect_chain.len();
            }
        }
        0
    }

    /// Return the parent submix identifier when the parent is still alive.
    pub fn get_parent_submix_id(&self) -> Option<u32> {
        self.parent_submix
            .upgrade()
            .map(|parent| lock_submix(&parent).id)
    }

    /// Return a strong reference to a live child submix.
    pub fn get_child_submixes(&self) -> Vec<Arc<Mutex<FMixerSubmix>>> {
        self.child_submixes
            .values()
            .filter_map(Weak::upgrade)
            .collect()
    }

    /// Set the parent weak reference and detach from the previous parent.
    pub fn set_parent_submix(&mut self, parent: Weak<Mutex<FMixerSubmix>>) {
        if self.parent_submix.ptr_eq(&parent) {
            return;
        }
        if let Some(old_parent) = self.parent_submix.upgrade() {
            lock_submix(&old_parent).child_submixes.remove(&self.id);
        }
        self.parent_submix = parent;
    }

    /// Add a child submix and register it by identifier.
    pub fn add_child_submix(&mut self, child: Weak<Mutex<FMixerSubmix>>) {
        if let Some(strong) = child.upgrade() {
            let id = lock_submix(&strong).id;
            self.child_submixes.insert(id, child);
        }
    }

    /// Remove a child submix by identifier.
    pub fn remove_child_submix(&mut self, submix_id: u32) {
        self.child_submixes.remove(&submix_id);
    }

    /// Add or update a source send to this submix.
    pub fn add_or_set_source_by_id(
        &mut self,
        source_id: i32,
        send_level: f32,
        stage: EMixerSourceSubmixSendStage,
    ) {
        self.mixer_source_ids.insert(
            source_id,
            FSubmixVoiceData {
                send_level,
                submix_send_stage: stage,
            },
        );
    }

    /// Remove a source send from this submix.
    pub fn remove_source_by_id(&mut self, source_id: i32) {
        self.mixer_source_ids.remove(&source_id);
    }

    /// Attach a patch input sending this submix's processed output into an audio bus.
    pub fn register_audio_bus(&mut self, key: FAudioBusKey, patch_input: FPatchInput) {
        self.audio_buses.insert(key, patch_input);
    }

    /// Detach an audio bus patch input from this submix.
    pub fn unregister_audio_bus(&mut self, key: &FAudioBusKey) {
        self.audio_buses.remove(key);
    }

    /// Add an effect to the current chain, deduplicating by preset identifier.
    pub fn add_sound_effect_submix(&mut self, effect: FSoundEffectSubmixPtr) {
        let preset_id = lock_effect(&effect).get_parent_preset_id();
        for info in &self.effect_chains {
            for existing in info.effect_chain.iter().flatten() {
                if lock_effect(existing).get_parent_preset_id() == preset_id {
                    return;
                }
            }
        }
        self.num_submix_effects += 1;
        if !self.effect_chains.is_empty() {
            for info in &mut self.effect_chains {
                if info.is_current_chain {
                    info.effect_chain.push(Some(effect));
                    return;
                }
            }
            return;
        }
        let mut info = FSubmixEffectFadeInfo::new();
        info.is_current_chain = true;
        info.effect_chain.push(Some(effect));
        self.effect_chains.push(info);
    }

    /// Remove an effect by its parent preset identifier.
    pub fn remove_sound_effect_submix(&mut self, submix_preset_id: u32) {
        for info in &mut self.effect_chains {
            for effect in &mut info.effect_chain {
                let matches = effect.as_ref().is_some_and(|effect| {
                    lock_effect(effect).get_parent_preset_id() == submix_preset_id
                });
                if matches {
                    *effect = None;
                    self.num_submix_effects -= 1;
                    return;
                }
            }
        }
    }

    /// Remove an effect at an index in the current chain.
    pub fn remove_sound_effect_submix_at_index(&mut self, index: usize) {
        for info in &mut self.effect_chains {
            if info.is_current_chain {
                let removed = info
                    .effect_chain
                    .get_mut(index)
                    .is_some_and(|effect| effect.take().is_some());
                if removed {
                    self.num_submix_effects -= 1;
                }
                return;
            }
        }
    }

    /// Clear every effect chain.
    pub fn clear_sound_effect_submixes(&mut self) {
        for info in &mut self.effect_chains {
            info.effect_chain.clear();
        }
        self.effect_chains.clear();
        self.num_submix_effects = 0;
    }

    /// Replace the current chain with an override chain that fades in.
    pub fn set_submix_effect_chain_override(
        &mut self,
        chain: Vec<FSoundEffectSubmixPtr>,
        fade_time_sec: f32,
    ) {
        for info in &mut self.effect_chains {
            info.is_current_chain = false;
            info.fade_volume.set(0.0, fade_time_sec);
        }
        let mut info = FSubmixEffectFadeInfo::new();
        info.is_current_chain = true;
        info.is_override = true;
        info.fade_volume = FDynamicParameter::new(0.0);
        info.fade_volume.set(1.0, fade_time_sec);
        info.effect_chain = chain.into_iter().map(Some).collect();
        self.effect_chains.push(info);
    }

    /// Fade an override chain out and restore the base chain.
    pub fn clear_submix_effect_chain_override(&mut self, fade_time_sec: f32) {
        for info in &mut self.effect_chains {
            if info.is_base_effect {
                info.is_current_chain = true;
                info.fade_volume.set(1.0, fade_time_sec);
            } else {
                info.is_current_chain = false;
                info.fade_volume.set(0.0, fade_time_sec);
            }
        }
    }

    /// Replace one effect in the current chain.
    pub fn replace_sound_effect_submix(&mut self, index: usize, effect: FSoundEffectSubmixPtr) {
        for info in &mut self.effect_chains {
            if info.is_current_chain {
                if let Some(slot) = info.effect_chain.get_mut(index) {
                    *slot = Some(effect);
                }
                return;
            }
        }
    }

    /// Return one effect from the current chain.
    pub fn get_submix_effect(&self, index: usize) -> Option<FSoundEffectSubmixPtr> {
        for info in &self.effect_chains {
            if info.is_current_chain {
                return info.effect_chain.get(index).and_then(Clone::clone);
            }
        }
        None
    }

    /// Scale the output volume by a modifier between zero and one.
    pub fn set_output_volume(&mut self, output_volume: f32) {
        self.volume_modifier = output_volume.clamp(0.0, 1.0);
    }

    /// Scale the dry level by a modifier between zero and one.
    pub fn set_dry_level(&mut self, dry_level: f32) {
        self.dry_level_modifier = dry_level.clamp(0.0, 1.0);
    }

    /// Scale the wet level by a modifier between zero and one.
    pub fn set_wet_level(&mut self, wet_level: f32) {
        self.wet_level_modifier = wet_level.clamp(0.0, 1.0);
    }

    /// Set the base output volume in decibels.
    pub fn set_volume_mod_base_db(&mut self, db: f32) {
        self.volume_mod_base_db = db.clamp(MIN_VOLUME_DECIBELS, 0.0);
    }

    /// Set the base dry level in decibels.
    pub fn set_dry_mod_base_db(&mut self, db: f32) {
        self.dry_mod_base_db = db.clamp(MIN_VOLUME_DECIBELS, 0.0);
    }

    /// Set the base wet level in decibels.
    pub fn set_wet_mod_base_db(&mut self, db: f32) {
        self.wet_mod_base_db = db.clamp(MIN_VOLUME_DECIBELS, 0.0);
    }

    /// Mute this submix while still updating its internal state.
    pub fn set_background_muted(&mut self, muted: bool) {
        self.background_muted = muted;
    }

    /// Process the submix graph, its sources and its effect chains.
    pub fn process_audio(
        &mut self,
        out_audio_buffer: &mut [f32],
        sample_rate: f32,
        source_mixer: &mut dyn FSubmixSourceMixer,
    ) {
        if self.num_channels == 0 {
            return;
        }
        let num_frames = out_audio_buffer.len() / self.num_channels;
        let num_samples = num_frames * self.num_channels;
        if num_samples == 0 {
            return;
        }
        self.num_samples = num_samples;
        self.input_buffer.clear();
        self.input_buffer.resize(num_samples, 0.0);
        self.mix_children(out_audio_buffer, sample_rate, source_mixer);
        self.mix_sources(source_mixer);
        self.prepare_dry_channel();
        if !self.effect_chains.is_empty() {
            self.process_effect_chains(num_frames, sample_rate);
        }
        self.mix_dry_channel();
        if self.background_muted {
            self.input_buffer.fill(0.0);
        }
        self.apply_output_volume();
        for patch_input in self.audio_buses.values_mut() {
            let _ =
                patch_input.push_audio(Some(&self.input_buffer), self.input_buffer.len() as i32);
        }
        float_array_math::array_mix_in(&self.input_buffer, out_audio_buffer, 1.0);
    }

    /// Process child submixes into this submix input buffer.
    fn mix_children(
        &mut self,
        _out_audio_buffer: &mut [f32],
        sample_rate: f32,
        source_mixer: &mut dyn FSubmixSourceMixer,
    ) {
        let mut children = Vec::new();
        let mut stale = Vec::new();
        for (id, weak) in &self.child_submixes {
            match weak.upgrade() {
                Some(child) => children.push(child),
                None => stale.push(*id),
            }
        }
        for id in stale {
            self.child_submixes.remove(&id);
        }
        for child in children {
            lock_submix(&child).process_audio(&mut self.input_buffer, sample_rate, source_mixer);
        }
    }

    /// Mix all registered source voices into this submix input buffer.
    fn mix_sources(&mut self, source_mixer: &mut dyn FSubmixSourceMixer) {
        let sources: Vec<(i32, FSubmixVoiceData)> = self
            .mixer_source_ids
            .iter()
            .map(|(source_id, data)| (*source_id, *data))
            .collect();
        self.filter_scratch_buffer
            .resize(self.input_buffer.len(), 0.0);
        for (source_id, data) in sources {
            source_mixer.mix_output_buffers(
                source_id,
                self.num_channels,
                data,
                self.id,
                &mut self.filter_scratch_buffer,
                &mut self.input_buffer,
            );
        }
    }

    /// Capture the input before effects when a dry path is active.
    fn prepare_dry_channel(&mut self) {
        self.target_dry_level = convert_to_linear(self.dry_mod_base_db) * self.dry_level_modifier;
        if !nearly_equal(self.target_dry_level, self.current_dry_level)
            || !nearly_zero(self.current_dry_level)
        {
            self.dry_channel_buffer = self.input_buffer.clone();
        } else {
            self.dry_channel_buffer.clear();
        }
    }

    /// Mix the dry buffer back into the submix input.
    fn mix_dry_channel(&mut self) {
        if self.dry_channel_buffer.is_empty() {
            return;
        }
        if nearly_equal(self.target_dry_level, self.current_dry_level) {
            float_array_math::array_multiply_by_constant_in_place(
                &mut self.dry_channel_buffer,
                self.target_dry_level,
            );
        } else {
            float_array_math::array_fade_in_place(
                &mut self.dry_channel_buffer,
                self.current_dry_level,
                self.target_dry_level,
            );
            self.current_dry_level = self.target_dry_level;
        }
        let dry = std::mem::take(&mut self.dry_channel_buffer);
        float_array_math::array_mix_in(&dry, &mut self.input_buffer, 1.0);
        self.dry_channel_buffer = dry;
    }

    /// Process all effect chains and crossfade their outputs.
    fn process_effect_chains(&mut self, num_frames: usize, sample_rate: f32) {
        if sample_rate <= 0.0 {
            return;
        }
        let num_samples = self.input_buffer.len();
        let delta_time_sec = num_frames as f32 / sample_rate;
        let mut input_data = FSoundEffectSubmixInputData {
            num_frames,
            num_channels: self.num_channels,
            num_device_channels: self.num_channels,
            audio_clock: 0.0,
            audio_buffer: Vec::new(),
        };
        self.submix_chain_mix_buffer.clear();
        self.submix_chain_mix_buffer.resize(num_samples, 0.0);
        let mut processed_an_effect = false;
        let mut total_start_fade = 0.0f32;
        let mut total_end_fade = 0.0f32;
        let mut index = self.effect_chains.len();
        while index > 0 {
            index -= 1;
            if self.effect_chains[index].effect_chain.is_empty() {
                continue;
            }
            if !self.effect_chains[index].is_current_chain
                && self.effect_chains[index].fade_volume.is_done()
            {
                if !self.effect_chains[index].is_base_effect {
                    self.effect_chains.swap_remove(index);
                }
                continue;
            }
            self.effect_chain_output_buffer.clear();
            self.effect_chain_output_buffer.resize(num_samples, 0.0);
            let effect_chain = self.effect_chains[index].effect_chain.clone();
            let result = generate_effect_chain_audio(
                &mut input_data,
                &self.input_buffer,
                &effect_chain,
                &mut self.effect_chain_output_buffer,
                self.num_channels,
            );
            processed_an_effect |= result;
            let start_fade_volume = self.effect_chains[index].fade_volume.get_value();
            self.effect_chains[index].fade_volume.update(delta_time_sec);
            let end_fade_volume = self.effect_chains[index].fade_volume.get_value();
            total_start_fade += start_fade_volume;
            total_end_fade += end_fade_volume;
            if result {
                float_array_math::array_mix_in_fade(
                    &self.effect_chain_output_buffer,
                    &mut self.submix_chain_mix_buffer,
                    start_fade_volume,
                    end_fade_volume,
                );
            } else {
                float_array_math::array_mix_in_fade(
                    &self.input_buffer,
                    &mut self.submix_chain_mix_buffer,
                    start_fade_volume,
                    end_fade_volume,
                );
            }
        }
        if processed_an_effect {
            let start_dry_gain = (1.0 - total_start_fade).clamp(0.0, 1.0);
            let end_dry_gain = (1.0 - total_end_fade).clamp(0.0, 1.0);
            if start_dry_gain > 0.0 || end_dry_gain > 0.0 {
                float_array_math::array_mix_in_fade(
                    &self.input_buffer,
                    &mut self.submix_chain_mix_buffer,
                    start_dry_gain,
                    end_dry_gain,
                );
            }
            self.input_buffer
                .copy_from_slice(&self.submix_chain_mix_buffer);
        }
        let target_wet_level = convert_to_linear(self.wet_mod_base_db) * self.wet_level_modifier;
        self.target_wet_level = target_wet_level;
        if !nearly_equal(target_wet_level, self.current_wet_level)
            || !nearly_equal(self.current_wet_level, 1.0)
        {
            if nearly_equal(target_wet_level, self.current_wet_level) {
                float_array_math::array_multiply_by_constant_in_place(
                    &mut self.input_buffer,
                    target_wet_level,
                );
            } else {
                float_array_math::array_fade_in_place(
                    &mut self.input_buffer,
                    self.current_wet_level,
                    target_wet_level,
                );
                self.current_wet_level = target_wet_level;
            }
        }
    }

    /// Apply the target output volume to the submix input.
    fn apply_output_volume(&mut self) {
        self.target_output_volume =
            convert_to_linear(self.volume_mod_base_db) * self.volume_modifier;
        if !nearly_equal(self.target_output_volume, self.current_output_volume)
            || !nearly_equal(self.current_output_volume, 1.0)
        {
            if nearly_equal(self.target_output_volume, self.current_output_volume) {
                float_array_math::array_multiply_by_constant_in_place(
                    &mut self.input_buffer,
                    self.target_output_volume,
                );
            } else {
                float_array_math::array_fade_in_place(
                    &mut self.input_buffer,
                    self.current_output_volume,
                    self.target_output_volume,
                );
                self.current_output_volume = self.target_output_volume;
            }
        }
    }
}
