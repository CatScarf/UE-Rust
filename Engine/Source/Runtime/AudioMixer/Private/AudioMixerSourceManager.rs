use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use ue_engine::sound_wave::USoundWave;

use signal_processing as resampler;
use signal_processing::interpolated_one_pole::{FInterpolatedHPF, FInterpolatedLPF};
use signal_processing::multithreaded_patching::{FPatchInput, FPatchOutputStrongPtr};
#[path = "AudioBusSubsystem.rs"]
pub mod audio_bus_subsystem;
#[path = "AudioDeviceNotificationSubsystem.rs"]
pub mod audio_device_notification_subsystem;
#[path = "../Classes/Generators/AudioGenerator.rs"]
pub mod audio_generator;
#[path = "AudioMixerBlueprintLibrary.rs"]
pub mod audio_mixer_blueprint_library;
#[path = "AudioMixerBuffer.rs"]
pub mod audio_mixer_buffer;
#[path = "Quartz/AudioMixerClock.rs"]
pub mod audio_mixer_clock;
#[path = "Quartz/AudioMixerClockHandle.rs"]
pub mod audio_mixer_clock_handle;
#[path = "Quartz/AudioMixerClockManager.rs"]
pub mod audio_mixer_clock_manager;
#[path = "AudioMixerCVars.rs"]
pub mod audio_mixer_cvars;
#[path = "AudioMixerEngineSubsystem.rs"]
pub mod audio_mixer_engine_subsystem;
#[path = "AudioMixerGeneratorSource.rs"]
pub mod audio_mixer_generator_source;
#[path = "AudioMixerModule.rs"]
pub mod audio_mixer_module;
#[path = "AudioOutputWatchdog.rs"]
pub mod audio_output_watchdog;
#[path = "AudioRenderSchedulerTester.rs"]
pub mod audio_render_scheduler_tester;
#[path = "AudioMixerBus.rs"]
pub mod bus;
#[path = "AudioMixerChannelMaps.rs"]
pub mod channel_maps;
#[path = "AudioMixerEffectsManager.rs"]
pub mod effects_manager;
#[path = "FileDecoder.rs"]
pub mod file_decoder;
#[path = "../Public/IAudioMixerGeneratorSource.rs"]
pub mod generator_source;
#[path = "LoudnessAccumulator.rs"]
pub mod loudness_accumulator;
#[path = "LoudnessBlockMeter.rs"]
pub mod loudness_block_meter;
#[path = "LoudnessMonitor.rs"]
pub mod loudness_monitor;
#[path = "LoudnessMonitorSubsystem.rs"]
pub mod loudness_monitor_subsystem;
#[path = "AudioMixerDevice.rs"]
pub mod mixer_device;
#[path = "Quartz/QuartzClockHandleErrors.rs"]
pub mod quartz_clock_handle_errors;
#[path = "Quartz/QuartzCommandImpl.rs"]
pub mod quartz_command_impl;
#[path = "Quartz/QuartzMetronome.rs"]
pub mod quartz_metronome;
#[path = "Quartz/AudioMixerQuantizedCommands.rs"]
pub mod quartz_quantized_commands;
#[path = "Quartz/QuartzSubsystem.rs"]
pub mod quartz_subsystem;
#[path = "AudioRenderScheduler.rs"]
pub mod render_scheduler;
#[path = "IAudioMixerRenderStep.rs"]
pub mod render_step;
#[path = "SoundFileIO/SoundFile.rs"]
pub mod sound_file;
#[path = "SoundFileIO/SoundFileIO.rs"]
pub mod sound_file_io;
#[path = "SoundFileIO/SoundFileIOEnums.rs"]
pub mod sound_file_io_enums;
#[path = "SoundFileIO/SoundFileIOManager.rs"]
pub mod sound_file_io_manager;
#[path = "SoundFileIO/SoundFileIOManagerImpl.rs"]
pub mod sound_file_io_manager_impl;
#[path = "SoundWaveDecoder.rs"]
pub mod sound_wave_decoder;
#[path = "Generators/SoundWaveScrubber.rs"]
pub mod sound_wave_scrubber;
#[path = "AudioMixerSource.rs"]
mod source;
#[path = "AudioMixerSourceBuffer.rs"]
pub mod source_buffer;
#[path = "AudioMixerSourceDecode.rs"]
pub mod source_decode;
#[path = "AudioMixerSourceOutputBuffer.rs"]
pub mod source_output_buffer;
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
#[path = "Components/SynthComponent.rs"]
pub mod synth_component;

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

struct FSubmixSendFilterState {
    settings: bus::FSendFilterSettings,
    lpf: FInterpolatedLPF,
    hpf: FInterpolatedHPF,
}

impl FSubmixSendFilterState {
    /// Allocate and initialize per-send filters at the mixer sample rate and channel count.
    fn new(settings: bus::FSendFilterSettings, sample_rate: f32, num_channels: usize) -> Self {
        let mut lpf = FInterpolatedLPF::new();
        let mut hpf = FInterpolatedHPF::new();
        lpf.init(sample_rate, num_channels.max(1));
        hpf.init(sample_rate, num_channels.max(1));
        Self { settings, lpf, hpf }
    }
}

pub struct FMixerSourceManager {
    sample_rate: u32,
    limit: usize,
    serial: i32,
    sources: BTreeMap<FSourceId, source::FMixerSource>,
    output_buffers: BTreeMap<FSourceId, source_output_buffer::FMixerSourceSubmixOutputBuffer>,
    source_channel_maps: BTreeMap<i32, (Vec<f32>, bool, bool)>,
    source_spat_params: BTreeMap<i32, source_output_buffer::FSpatializationParams>,
    submix_send_filters: BTreeMap<(i32, u32), FSubmixSendFilterState>,
    submixes: BTreeMap<u32, Arc<Mutex<submix::FMixerSubmix>>>,
    master_submix_id: u32,
    next_submix_id: u32,
    buses: BTreeMap<bus::FAudioBusKey, bus::FMixerAudioBus>,
    effects_manager: effects_manager::FAudioMixerEffectsManager,
    render_scheduler: render_scheduler::FAudioRenderScheduler,
    mono_upmix_method: channel_maps::EMonoChannelUpmixMethod,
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
            output_buffers: BTreeMap::new(),
            source_channel_maps: BTreeMap::new(),
            source_spat_params: BTreeMap::new(),
            submix_send_filters: BTreeMap::new(),
            submixes,
            master_submix_id: 0,
            next_submix_id: 1,
            buses: BTreeMap::new(),
            effects_manager: effects_manager::FAudioMixerEffectsManager::new(None, None),
            render_scheduler: render_scheduler::FAudioRenderScheduler::new(),
            mono_upmix_method: channel_maps::EMonoChannelUpmixMethod::EqualPower,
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

    /// Pause a source voice until its scheduled Quartz quantization boundary fires.
    pub fn pause_sound_for_quantization_command(&mut self, source_id: FSourceId) {
        if let Some(source) = self.sources.get_mut(&source_id) {
            source.pause_for_quantization(true);
        }
    }

    /// Set the sub-buffer frame delay used when unpausing a quantized voice inside a block.
    pub fn set_sub_buffer_delay_for_sound(&mut self, source_id: FSourceId, frames_to_delay: i32) {
        if let Some(source) = self.sources.get_mut(&source_id) {
            source.set_sub_buffer_delay_frames(frames_to_delay.max(0) as usize);
        }
    }

    /// Release a source's Quartz quantization pause once its musical boundary arrives.
    pub fn unpause_sound_for_quantization_command(&mut self, source_id: FSourceId) {
        if let Some(source) = self.sources.get_mut(&source_id) {
            source.pause_for_quantization(false);
        }
    }

    /// Stop a source whose quantized play command was canceled before execution.
    pub fn cancel_quantized_sound(&mut self, source_id: FSourceId) -> bool {
        self.stop(source_id, 0)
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
        self.render_scheduler.render_block(true);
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
        for (&id, buf) in &source_buffers {
            self.update_source_output_buffer(FSourceId(id), frames, buf);
        }
        if let Some(master) = self.submixes.get(&self.master_submix_id).cloned() {
            let mut interleaved_output = vec![0.0f32; frames * 2];
            let mut mixer = FSourceSubmixMixer {
                source_buffers: &source_buffers,
                output_buffers: &self.output_buffers,
                send_filters: &mut self.submix_send_filters,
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

    /// Configure a per-source channel gain matrix (`2 x 2` default) and optional 3D ramping.
    pub fn set_source_channel_map(
        &mut self,
        source_id: FSourceId,
        channel_map: &[f32],
        b_is_3d: bool,
        b_is_center_channel_only: bool,
    ) -> Result<(), String> {
        if !self.sources.contains_key(&source_id) {
            return Err(format!("Missing audio source {source_id:?}"));
        }
        self.source_channel_maps.insert(
            source_id.0,
            (channel_map.to_vec(), b_is_3d, b_is_center_channel_only),
        );
        if let Some(buf) = self.output_buffers.get_mut(&source_id) {
            if buf.is_3d() != b_is_3d {
                buf.reset(
                    &source_output_buffer::FMixerSourceSubmixOutputBufferSettings {
                        num_source_channels: 2,
                        num_output_channels: 2,
                        b_is_3d,
                        b_is_vorbis: false,
                        b_is_soundfield: false,
                    },
                );
            }
            let _ = buf.set_channel_map_with_device(
                channel_map,
                b_is_center_channel_only,
                self.mono_upmix_method,
            );
        }
        Ok(())
    }

    /// Update spatialization metadata evaluated by a source's submix output buffer.
    pub fn set_source_spatialization_params(
        &mut self,
        source_id: FSourceId,
        params: source_output_buffer::FSpatializationParams,
    ) -> Result<(), String> {
        if !self.sources.contains_key(&source_id) {
            return Err(format!("Missing audio source {source_id:?}"));
        }
        self.source_spat_params.insert(source_id.0, params);
        Ok(())
    }

    /// Configure a submix send with LPF/HPF send filter settings.
    pub fn set_submix_send_with_filter(
        &mut self,
        source_id: FSourceId,
        submix_id: u32,
        send_level: f32,
        stage: submix::EMixerSourceSubmixSendStage,
        filter: bus::FSendFilterSettings,
    ) -> Result<(), String> {
        self.set_submix_send(source_id, submix_id, send_level, stage)?;
        let channels = self
            .submixes
            .get(&submix_id)
            .map(|s| submix::lock_submix(s).get_submix_channels())
            .unwrap_or(2);
        if filter.is_filtering() {
            self.submix_send_filters.insert(
                (source_id.0, submix_id),
                FSubmixSendFilterState::new(filter, self.sample_rate as f32, channels),
            );
        } else {
            self.submix_send_filters.remove(&(source_id.0, submix_id));
        }
        Ok(())
    }

    /// Inspect a source's `FMixerSourceSubmixOutputBuffer` if present.
    pub fn get_source_output_buffer(
        &self,
        source_id: FSourceId,
    ) -> Option<&source_output_buffer::FMixerSourceSubmixOutputBuffer> {
        self.output_buffers.get(&source_id)
    }

    /// Register a scheduled audio render step on this mixer.
    pub fn add_render_step(
        &mut self,
        id: render_scheduler::FAudioRenderStepId,
        step: render_scheduler::FAudioRenderStepPtr,
    ) -> bool {
        self.render_scheduler.add_step(id, step)
    }

    /// Unregister a scheduled audio render step by identifier.
    pub fn remove_render_step(&mut self, id: render_scheduler::FAudioRenderStepId) -> bool {
        self.render_scheduler.remove_step(id)
    }

    /// Declare an ordering dependency between two scheduled render steps.
    pub fn add_render_dependency(
        &mut self,
        first_step: render_scheduler::FAudioRenderStepId,
        second_step: render_scheduler::FAudioRenderStepId,
    ) {
        self.render_scheduler
            .add_dependency(first_step, second_step);
    }

    /// Borrow the audio render scheduler for diagnostics.
    pub fn get_render_scheduler(&self) -> &render_scheduler::FAudioRenderScheduler {
        &self.render_scheduler
    }

    /// Connect a patch input to an audio bus, creating an automatic bus when absent.
    pub fn add_pending_audio_bus_connection_input(
        &mut self,
        key: bus::FAudioBusKey,
        num_channels: usize,
        b_is_automatic: bool,
        patch_input: FPatchInput,
    ) {
        let entry = self
            .buses
            .entry(key)
            .or_insert_with(|| bus::FMixerAudioBus::new(b_is_automatic, num_channels, key, 0));
        entry.add_new_patch_input(&patch_input);
    }

    /// Connect a patch output to an audio bus, creating an automatic bus when absent.
    pub fn add_pending_audio_bus_connection_output(
        &mut self,
        key: bus::FAudioBusKey,
        num_channels: usize,
        b_is_automatic: bool,
        patch_output: FPatchOutputStrongPtr,
    ) {
        let entry = self
            .buses
            .entry(key)
            .or_insert_with(|| bus::FMixerAudioBus::new(b_is_automatic, num_channels, key, 0));
        entry.add_new_patch_output(&patch_output);
    }

    /// Synchronize and evaluate a source's `FMixerSourceSubmixOutputBuffer` for this block.
    fn update_source_output_buffer(&mut self, id: FSourceId, frames: usize, interleaved: &[f32]) {
        let (b_is_3d, b_center_only, custom_map) = match self.source_channel_maps.get(&id.0) {
            Some((map, is_3d, center)) => (*is_3d, *center, Some(map.as_slice())),
            None => (false, false, None),
        };
        let buf = self.output_buffers.entry(id).or_insert_with(|| {
            let mut created =
                source_output_buffer::FMixerSourceSubmixOutputBuffer::new(2, 2, frames);
            created.reset(
                &source_output_buffer::FMixerSourceSubmixOutputBufferSettings {
                    num_source_channels: 2,
                    num_output_channels: 2,
                    b_is_3d,
                    b_is_vorbis: false,
                    b_is_soundfield: false,
                },
            );
            created
        });
        buf.set_num_frames(frames);
        if let Some(map) = custom_map {
            buf.set_channel_map_with_device(map, b_center_only, self.mono_upmix_method);
        } else {
            buf.set_channel_map(&[1.0, 0.0, 0.0, 1.0], &[1.0, 0.0, 0.0, 1.0]);
        }
        buf.set_pre_attenuation_source_buffer(Some(interleaved));
        buf.set_post_attenuation_source_buffer(Some(interleaved));
        let spat = self
            .source_spat_params
            .get(&id.0)
            .copied()
            .unwrap_or_default();
        buf.compute_output(&spat);
    }

    /// Remove a source from every submix and audio bus send list.
    fn remove_source_from_submixes_and_buses(&mut self, source_id: i32) {
        self.output_buffers.remove(&FSourceId(source_id));
        self.source_channel_maps.remove(&source_id);
        self.source_spat_params.remove(&source_id);
        self.submix_send_filters
            .retain(|&(src, _), _| src != source_id);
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
    output_buffers: &'a BTreeMap<FSourceId, source_output_buffer::FMixerSourceSubmixOutputBuffer>,
    send_filters: &'a mut BTreeMap<(i32, u32), FSubmixSendFilterState>,
}

impl submix::FSubmixSourceMixer for FSourceSubmixMixer<'_> {
    fn mix_output_buffers(
        &mut self,
        source_id: i32,
        num_output_channels: usize,
        send: submix::FSubmixVoiceData,
        submix_id: u32,
        filter_scratch_buffer: &mut [f32],
        out_wet_buffer: &mut [f32],
    ) {
        if send.send_level <= 0.0 || num_output_channels == 0 {
            return;
        }
        if let Some(out_buf) = self.output_buffers.get(&FSourceId(source_id))
            && out_buf.get_num_output_channels() == num_output_channels
        {
            if let Some(filter_state) = self.send_filters.get_mut(&(source_id, submix_id))
                && filter_state.settings.is_filtering()
            {
                out_buf.mix_output_filtered(
                    send.send_level,
                    send.submix_send_stage,
                    &filter_state.settings,
                    &mut filter_state.lpf,
                    &mut filter_state.hpf,
                    filter_scratch_buffer,
                    out_wet_buffer,
                );
            } else {
                out_buf.mix_output(send.send_level, send.submix_send_stage, out_wet_buffer);
            }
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
