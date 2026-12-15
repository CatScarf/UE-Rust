use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use ue_engine::sound_wave::USoundWave;

use signal_processing as resampler;
#[path = "../Classes/Generators/AudioGenerator.rs"]
pub mod audio_generator;
#[path = "Quartz/AudioMixerClock.rs"]
pub mod audio_mixer_clock;
#[path = "AudioMixerCVars.rs"]
pub mod audio_mixer_cvars;
#[path = "AudioMixerGeneratorSource.rs"]
pub mod audio_mixer_generator_source;
#[path = "AudioMixerBus.rs"]
pub mod bus;
#[path = "AudioMixerChannelMaps.rs"]
pub mod channel_maps;
#[path = "AudioMixerEffectsManager.rs"]
pub mod effects_manager;
#[path = "../Public/IAudioMixerGeneratorSource.rs"]
pub mod generator_source;
#[path = "LoudnessAccumulator.rs"]
pub mod loudness_accumulator;
#[path = "LoudnessBlockMeter.rs"]
pub mod loudness_block_meter;
#[path = "AudioMixerDevice.rs"]
pub mod mixer_device;
#[path = "Quartz/QuartzClockHandleErrors.rs"]
pub mod quartz_clock_handle_errors;
#[path = "IAudioMixerRenderStep.rs"]
pub mod render_step;
#[path = "SoundFileIO/SoundFile.rs"]
pub mod sound_file;
#[path = "SoundFileIO/SoundFileIOEnums.rs"]
pub mod sound_file_io_enums;
#[path = "AudioMixerSource.rs"]
mod source;
#[path = "AudioMixerSourceBuffer.rs"]
pub mod source_buffer;
#[path = "AudioMixerSourceDecode.rs"]
pub mod source_decode;
#[path = "AudioMixerSourceVoice.rs"]
pub mod source_voice;
#[path = "AudioMixerSubmix.rs"]
pub mod submix;
#[path = "Effects/AudioMixerSubmixEffectDynamicsProcessor.rs"]
pub mod submix_effect_dynamics;
#[path = "Effects/AudioMixerSubmixEffectEQ.rs"]
pub mod submix_effect_eq;
#[path = "Effects/AudioMixerSubmixEffectReverb.rs"]
pub mod submix_effect_reverb;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct FSourceId(i32);

impl FSourceId {
    /// Return the stable integer identifier used by submixes and buses.
    pub fn get_id(self) -> i32 {
        self.0
    }
}

#[derive(Clone, Copy)]
pub struct FPlaybackParameters {
    pub volume: f32,
    pub pan: f32,
    pub pitch: f32,
    pub looping: Option<bool>,
    pub start_time: f64,
    pub delay: f64,
}

impl Default for FPlaybackParameters {
    /// Inherit looping from the asset and leave its pitch and volume unchanged.
    fn default() -> Self {
        Self {
            volume: 1.,
            pan: 0.,
            pitch: 1.,
            looping: None,
            start_time: 0.,
            delay: 0.,
        }
    }
}

pub struct FMixerSourceManager {
    sample_rate: u32,
    limit: usize,
    serial: i32,
    sources: BTreeMap<FSourceId, source::FMixerSource>,
    submixes: BTreeMap<u32, Arc<Mutex<submix::FMixerSubmix>>>,
    master_submix_id: u32,
    next_submix_id: u32,
    buses: BTreeMap<bus::FAudioBusKey, bus::FMixerAudioBus>,
    effects_manager: effects_manager::FAudioMixerEffectsManager,
}

impl FMixerSourceManager {
    /// Initialize the stereo mix clock independently of the platform audio backend.
    pub fn new(sample_rate: u32, limit: usize) -> Result<Self, String> {
        if !(8000..=384000).contains(&sample_rate) || limit == 0 {
            return Err(format!(
                "Invalid mixer configuration {sample_rate} Hz with {limit} voices"
            ));
        }
        let master = Arc::new(Mutex::new(submix::FMixerSubmix::new(
            0,
            "Master".to_string(),
            2,
        )));
        let mut submixes = BTreeMap::new();
        submixes.insert(0, master);
        Ok(Self {
            sample_rate,
            limit,
            serial: 0,
            sources: BTreeMap::new(),
            submixes,
            master_submix_id: 0,
            next_submix_id: 1,
            buses: BTreeMap::new(),
            effects_manager: effects_manager::FAudioMixerEffectsManager::new(None, None),
        })
    }

    /// Allocate a stable source handle without recycling IDs held by finished components.
    pub fn play(
        &mut self,
        wave: Arc<USoundWave>,
        params: FPlaybackParameters,
    ) -> Result<FSourceId, String> {
        if self.sources.len() >= self.limit {
            return Err(format!("All {} mixer voices are busy", self.limit));
        }
        let source = source::FMixerSource::new(wave, self.sample_rate, params)
            .map_err(|e| format!("Create audio source: {e}"))?;
        self.serial = self
            .serial
            .checked_add(1)
            .ok_or("Audio source ID exhausted")?;
        let id = FSourceId(self.serial);
        self.sources.insert(id, source);
        if let Some(master) = self.submixes.get(&self.master_submix_id) {
            submix::lock_submix(master).add_or_set_source_by_id(
                id.0,
                1.0,
                submix::EMixerSourceSubmixSendStage::PostDistanceAttenuation,
            );
        }
        Ok(id)
    }

    /// Roll back allocation if any connected wave fails to join the mix.
    pub fn play_cue(
        &mut self,
        cue: &ue_engine::sound_cue::USoundCue,
    ) -> Result<Vec<FSourceId>, String> {
        if cue.instances.is_empty() || cue.instances.len() > self.limit - self.sources.len() {
            return Err(format!(
                "Cannot allocate {} cue voices",
                cue.instances.len()
            ));
        }
        let mut handles = Vec::with_capacity(cue.instances.len());
        for instance in &cue.instances {
            let params = FPlaybackParameters {
                volume: instance.volume,
                pitch: instance.pitch,
                looping: Some(instance.looping),
                delay: instance.start,
                ..Default::default()
            };
            match self.play(instance.wave.clone(), params) {
                Ok(id) => handles.push(id),
                Err(e) => {
                    for id in handles {
                        self.sources.remove(&id);
                        self.remove_source_from_submixes_and_buses(id.0);
                    }
                    return Err(format!("Create cue voice: {e}"));
                }
            }
        }
        Ok(handles)
    }

    /// Ramp volume, pan and pitch to new values over a device-frame interval.
    pub fn update(
        &mut self,
        id: FSourceId,
        volume: f32,
        pan: f32,
        pitch: f32,
        frames: usize,
    ) -> Result<(), String> {
        self.sources
            .get_mut(&id)
            .ok_or_else(|| format!("Missing audio source {id:?}"))?
            .update(volume, pan, pitch, frames)
            .map_err(|e| format!("Update {id:?}: {e}"))
    }

    /// Pause or resume a retained voice without seeking.
    pub fn pause(&mut self, id: FSourceId, paused: bool) -> Result<(), String> {
        let source = self
            .sources
            .get_mut(&id)
            .ok_or_else(|| format!("Cannot pause missing source {id:?}"))?;
        source.pause(paused);
        Ok(())
    }

    /// Stop immediately or let the voice release into the next mixer blocks.
    pub fn stop(&mut self, id: FSourceId, frames: usize) -> bool {
        if frames == 0 {
            if self.sources.remove(&id).is_some() {
                self.remove_source_from_submixes_and_buses(id.0);
                return true;
            }
            return false;
        }
        if let Some(source) = self.sources.get_mut(&id) {
            source.release(frames);
            true
        } else {
            false
        }
    }

    /// Accumulate active sources through the submix graph and audio buses.
    pub fn mix(&mut self, output: &mut [[f32; 2]]) -> usize {
        output.fill([0.; 2]);
        let frames = output.len();
        let mut source_buffers = BTreeMap::new();
        let mut finished = Vec::new();
        let mut valid = 0;
        for (id, voice) in self.sources.iter_mut() {
            let mut temp = vec![[0.0f32; 2]; frames];
            let (keep, written) = voice.mix(&mut temp);
            valid = valid.max(written);
            let mut interleaved = Vec::with_capacity(frames * 2);
            for frame in &temp {
                interleaved.push(frame[0]);
                interleaved.push(frame[1]);
            }
            source_buffers.insert(id.0, interleaved);
            if !keep {
                finished.push(*id);
            }
        }
        if let Some(master) = self.submixes.get(&self.master_submix_id).cloned() {
            let mut interleaved_output = vec![0.0f32; frames * 2];
            let mut mixer = FSourceSubmixMixer {
                source_buffers: &source_buffers,
            };
            submix::lock_submix(&master).process_audio(
                &mut interleaved_output,
                self.sample_rate as f32,
                &mut mixer,
            );
            for (frame, output_frame) in output.iter_mut().enumerate() {
                output_frame[0] = interleaved_output[frame * 2];
                output_frame[1] = interleaved_output[frame * 2 + 1];
            }
        }
        let provider = FSourceBusMixer {
            source_buffers: &source_buffers,
        };
        for audio_bus in self.buses.values_mut() {
            audio_bus.update();
            audio_bus.set_num_frames(frames);
            audio_bus.mix_buffer(&provider);
        }
        for id in finished {
            self.sources.remove(&id);
            self.remove_source_from_submixes_and_buses(id.0);
        }
        valid
    }

    /// Report the number of allocated voices including paused and releasing sources.
    pub fn active(&self) -> usize {
        self.sources.len()
    }

    /// Return the identifier of the master submix.
    pub fn get_master_submix_id(&self) -> u32 {
        self.master_submix_id
    }

    /// Borrow the manager that updates master reverb and EQ submix effects.
    pub fn get_effects_manager(&mut self) -> &mut effects_manager::FAudioMixerEffectsManager {
        &mut self.effects_manager
    }

    /// Create a new stereo submix and return its identifier.
    pub fn add_submix(&mut self, name: &str) -> Result<u32, String> {
        let id = self
            .next_submix_id
            .checked_add(1)
            .ok_or("Submix identifier exhausted")?;
        let submix_id = self.next_submix_id;
        self.next_submix_id = id;
        self.submixes.insert(
            submix_id,
            Arc::new(Mutex::new(submix::FMixerSubmix::new(
                submix_id,
                name.to_string(),
                2,
            ))),
        );
        Ok(submix_id)
    }

    /// Return a shared handle to a submix by identifier.
    pub fn get_submix(&self, submix_id: u32) -> Option<Arc<Mutex<submix::FMixerSubmix>>> {
        self.submixes.get(&submix_id).cloned()
    }

    /// Reparent a submix and register it as a child of the new parent.
    pub fn set_submix_parent(&mut self, child_id: u32, parent_id: u32) -> Result<(), String> {
        if child_id == parent_id {
            return Err("A submix cannot be its own parent".into());
        }
        let child = self
            .get_submix(child_id)
            .ok_or_else(|| format!("Missing child submix {child_id}"))?;
        let parent = self
            .get_submix(parent_id)
            .ok_or_else(|| format!("Missing parent submix {parent_id}"))?;
        submix::lock_submix(&child).set_parent_submix(Arc::downgrade(&parent));
        submix::lock_submix(&parent).add_child_submix(Arc::downgrade(&child));
        Ok(())
    }

    /// Route a playing source to a submix with a send level and stage.
    pub fn set_submix_send(
        &mut self,
        source_id: FSourceId,
        submix_id: u32,
        send_level: f32,
        stage: submix::EMixerSourceSubmixSendStage,
    ) -> Result<(), String> {
        if !self.sources.contains_key(&source_id) {
            return Err(format!("Missing audio source {source_id:?}"));
        }
        if !send_level.is_finite() || send_level < 0.0 {
            return Err(format!("Invalid submix send level {send_level}"));
        }
        let target = self
            .get_submix(submix_id)
            .ok_or_else(|| format!("Missing submix {submix_id}"))?;
        submix::lock_submix(&target).add_or_set_source_by_id(source_id.0, send_level, stage);
        Ok(())
    }

    /// Remove a source send from a submix.
    pub fn clear_submix_send(
        &mut self,
        source_id: FSourceId,
        submix_id: u32,
    ) -> Result<(), String> {
        if !self.sources.contains_key(&source_id) {
            return Err(format!("Missing audio source {source_id:?}"));
        }
        let target = self
            .get_submix(submix_id)
            .ok_or_else(|| format!("Missing submix {submix_id}"))?;
        submix::lock_submix(&target).remove_source_by_id(source_id.0);
        Ok(())
    }

    /// Start and register an audio bus.
    pub fn start_audio_bus(
        &mut self,
        key: bus::FAudioBusKey,
        num_channels: usize,
        b_is_automatic: bool,
    ) -> Result<(), String> {
        if self.buses.contains_key(&key) {
            return Err(format!("Audio bus {key:?} is already active"));
        }
        self.buses.insert(
            key,
            bus::FMixerAudioBus::new(b_is_automatic, num_channels, key, 0),
        );
        Ok(())
    }

    /// Stop and remove an audio bus.
    pub fn stop_audio_bus(&mut self, key: &bus::FAudioBusKey) -> bool {
        self.buses.remove(key).is_some()
    }

    /// Borrow an active audio bus by key.
    pub fn get_audio_bus(&self, key: &bus::FAudioBusKey) -> Option<&bus::FMixerAudioBus> {
        self.buses.get(key)
    }

    /// Add or update a source send to an audio bus.
    pub fn set_bus_send_info(
        &mut self,
        source_id: FSourceId,
        send_type: bus::EBusSendType,
        bus_key: bus::FAudioBusKey,
        send_level: f32,
        filter: bus::FSendFilterSettings,
    ) -> Result<(), String> {
        if !self.sources.contains_key(&source_id) {
            return Err(format!("Missing audio source {source_id:?}"));
        }
        if !send_level.is_finite() || send_level < 0.0 {
            return Err(format!("Invalid audio bus send level {send_level}"));
        }
        let audio_bus = self
            .buses
            .get_mut(&bus_key)
            .ok_or_else(|| format!("Missing audio bus {bus_key:?}"))?;
        let mut send = bus::FAudioBusSend {
            source_id: source_id.0,
            wave_instance_play_order: source_id.0 as u32,
            send_level,
            filter,
            lpf: signal_processing::interpolated_one_pole::FInterpolatedLPF::new(),
            hpf: signal_processing::interpolated_one_pole::FInterpolatedHPF::new(),
        };
        if send.filter.is_filtering() {
            send.init_filters(self.sample_rate as f32, 2);
        }
        audio_bus.add_send(send_type, send);
        Ok(())
    }

    /// Remove a source send from an audio bus.
    pub fn clear_bus_send_info(
        &mut self,
        source_id: FSourceId,
        send_type: bus::EBusSendType,
        bus_key: &bus::FAudioBusKey,
    ) -> Result<(), String> {
        if !self.sources.contains_key(&source_id) {
            return Err(format!("Missing audio source {source_id:?}"));
        }
        let audio_bus = self
            .buses
            .get_mut(bus_key)
            .ok_or_else(|| format!("Missing audio bus {bus_key:?}"))?;
        audio_bus.remove_send(send_type, source_id.0);
        Ok(())
    }

    /// Remove a source from every submix and audio bus send list.
    fn remove_source_from_submixes_and_buses(&mut self, source_id: i32) {
        for target in self.submixes.values() {
            submix::lock_submix(target).remove_source_by_id(source_id);
        }
        for audio_bus in self.buses.values_mut() {
            audio_bus.remove_send(bus::EBusSendType::PreEffect, source_id);
            audio_bus.remove_send(bus::EBusSendType::PostEffect, source_id);
            audio_bus.remove_send(bus::EBusSendType::PostAttenuation, source_id);
        }
    }
}

struct FSourceSubmixMixer<'a> {
    source_buffers: &'a BTreeMap<i32, Vec<f32>>,
}

impl submix::FSubmixSourceMixer for FSourceSubmixMixer<'_> {
    fn mix_output_buffers(
        &mut self,
        source_id: i32,
        num_output_channels: usize,
        send: submix::FSubmixVoiceData,
        _submix_id: u32,
        _filter_scratch_buffer: &mut [f32],
        out_wet_buffer: &mut [f32],
    ) {
        if send.send_level <= 0.0 || num_output_channels == 0 {
            return;
        }
        let Some(source) = self.source_buffers.get(&source_id) else {
            return;
        };
        let frames = out_wet_buffer.len() / num_output_channels;
        submix::mix_source_into_buffer(
            source,
            2,
            num_output_channels,
            send.send_level,
            frames,
            out_wet_buffer,
        );
    }
}

struct FSourceBusMixer<'a> {
    source_buffers: &'a BTreeMap<i32, Vec<f32>>,
}

impl bus::FMixerAudioBusSourceProvider for FSourceBusMixer<'_> {
    fn get_source_buffer(&self, source_id: i32, _send_type: bus::EBusSendType) -> Option<&[f32]> {
        self.source_buffers.get(&source_id).map(Vec::as_slice)
    }

    fn get_source_num_channels(&self, source_id: i32) -> usize {
        if self.source_buffers.contains_key(&source_id) {
            2
        } else {
            0
        }
    }
}
