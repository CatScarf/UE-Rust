use crossbeam_queue::SegQueue;
use hashbrown::{HashMap, HashSet};
use std::sync::atomic::{AtomicI32, Ordering};

/// One-shot audio trigger payload queued by simulation threads matching `FAudioParticleData`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FAudioParticleData {
    pub position: [f32; 3],
    pub rotation: [f32; 3],
    pub volume: f32,
    pub pitch: f32,
    pub start_time: f32,
    pub particle_id: i32,
}

impl Default for FAudioParticleData {
    fn default() -> Self {
        Self {
            position: [0.0; 3],
            rotation: [0.0; 3],
            volume: 1.0,
            pitch: 1.0,
            start_time: 0.0,
            particle_id: -1,
        }
    }
}

/// Typed audio parameter value matching `FAudioParameter` variants used by Niagara Audio Player.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ENiagaraAudioParamValue {
    Bool(bool),
    Int(i32),
    Float(f32),
}

/// Named initial sound cue parameter passed at spawn time matching `FAudioInitialParamData`.
#[derive(Clone, Debug, PartialEq)]
pub struct FAudioInitialParamData {
    pub particle_id: i32,
    pub param_name: String,
    pub value: ENiagaraAudioParamValue,
}

/// Dynamic user-parameter settings overriding concurrency/attenuation matching `UNiagaraDataInterfaceAudioPlayerSettings`.
#[derive(Clone, Debug, PartialEq)]
pub struct UNiagaraDataInterfaceAudioPlayerSettings {
    pub b_override_concurrency: bool,
    pub concurrency_name: Option<String>,
    pub b_override_attenuation_settings: bool,
    pub inner_radius: f32,
    pub falloff_distance: f32,
}

impl Default for UNiagaraDataInterfaceAudioPlayerSettings {
    fn default() -> Self {
        Self {
            b_override_concurrency: true,
            concurrency_name: None,
            b_override_attenuation_settings: true,
            inner_radius: 400.0,
            falloff_distance: 3600.0,
        }
    }
}

/// Active persistent audio voice state tracked per particle handle.
#[derive(Clone, Debug, PartialEq)]
pub struct FPersistentAudioVoiceState {
    pub handle: i32,
    pub sound_name: String,
    pub position: [f32; 3],
    pub rotation: [f32; 3],
    pub volume: f32,
    pub pitch: f32,
    pub b_paused: bool,
    pub b_playing: bool,
    pub params: HashMap<String, ENiagaraAudioParamValue>,
}

/// Record of one-shot sound played during `per_instance_tick_post_simulate`.
#[derive(Clone, Debug, PartialEq)]
pub struct FPlayedOneShotSound {
    pub sound_name: String,
    pub particle: FAudioParticleData,
    pub initial_params: Vec<(String, ENiagaraAudioParamValue)>,
}

/// Queued persistent audio mutation executed on the game thread post-simulate.
pub enum EPersistentAudioAction {
    EnsurePlaying {
        handle: i32,
        position: [f32; 3],
        rotation: [f32; 3],
        volume: f32,
        pitch: f32,
    },
    UpdateVolume {
        handle: i32,
        volume: f32,
    },
    UpdatePitch {
        handle: i32,
        pitch: f32,
    },
    UpdateLocation {
        handle: i32,
        position: [f32; 3],
    },
    UpdateRotation {
        handle: i32,
        rotation: [f32; 3],
    },
    SetPaused {
        handle: i32,
        b_paused: bool,
    },
    SetParameter {
        handle: i32,
        param_name: String,
        value: ENiagaraAudioParamValue,
    },
}

/// Per-instance lock-free queues and voice mappings matching `FAudioPlayerInterface_InstanceData`.
pub struct FAudioPlayerInterfaceInstanceData {
    pub play_audio_queue: SegQueue<FAudioParticleData>,
    pub initial_param_data_queue: SegQueue<FAudioInitialParamData>,
    pub persistent_audio_action_queue: SegQueue<EPersistentAudioAction>,
    handle_count: AtomicI32,
    pub persistent_audio_mapping: HashMap<i32, FPersistentAudioVoiceState>,
    pub played_one_shots: Vec<FPlayedOneShotSound>,
    pub stopped_persistent_handles: Vec<i32>,
    pub sound_to_play: Option<String>,
    pub parameter_names: Vec<String>,
    pub global_initial_parameter_values: HashMap<String, ENiagaraAudioParamValue>,
    pub max_plays_per_tick: i32,
    pub b_stop_when_component_is_destroyed: bool,
    pub b_valid_one_shot_sound: bool,
    pub b_sound_to_play_is_looping: bool,
    pub b_only_active_during_gameplay: bool,
}

impl Default for FAudioPlayerInterfaceInstanceData {
    fn default() -> Self {
        Self {
            play_audio_queue: SegQueue::new(),
            initial_param_data_queue: SegQueue::new(),
            persistent_audio_action_queue: SegQueue::new(),
            handle_count: AtomicI32::new(0),
            persistent_audio_mapping: HashMap::new(),
            played_one_shots: Vec::new(),
            stopped_persistent_handles: Vec::new(),
            sound_to_play: None,
            parameter_names: Vec::new(),
            global_initial_parameter_values: HashMap::new(),
            max_plays_per_tick: 0,
            b_stop_when_component_is_destroyed: true,
            b_valid_one_shot_sound: false,
            b_sound_to_play_is_looping: false,
            b_only_active_during_gameplay: false,
        }
    }
}

impl FAudioPlayerInterfaceInstanceData {
    /// Allocate the next monotonic persistent audio handle (> 0).
    pub fn next_handle(&self) -> i32 {
        self.handle_count.fetch_add(1, Ordering::AcqRel) + 1
    }
}

/// Niagara data interface triggering one-shot and persistent audio matching `UNiagaraDataInterfaceAudioPlayer`.
#[derive(Clone, Debug, PartialEq)]
pub struct UNiagaraDataInterfaceAudioPlayer {
    pub sound_to_play: Option<String>,
    pub b_sound_is_looping: bool,
    pub parameter_names: Vec<String>,
    pub b_limit_plays_per_tick: bool,
    pub max_plays_per_tick: i32,
    pub b_stop_when_component_is_destroyed: bool,
    pub b_allow_looping_one_shot_sounds: bool,
    pub b_only_active_during_gameplay: bool,
}

impl Default for UNiagaraDataInterfaceAudioPlayer {
    /// Initialize defaults matching UE 6 `UNiagaraDataInterfaceAudioPlayer` constructor.
    fn default() -> Self {
        Self {
            sound_to_play: None,
            b_sound_is_looping: false,
            parameter_names: Vec::new(),
            b_limit_plays_per_tick: true,
            max_plays_per_tick: 10,
            b_stop_when_component_is_destroyed: true,
            b_allow_looping_one_shot_sounds: false,
            b_only_active_during_gameplay: false,
        }
    }
}

impl UNiagaraDataInterfaceAudioPlayer {
    /// Initialize per-instance audio player state (`InitPerInstanceData`).
    pub fn init_per_instance_data(&self) -> FAudioPlayerInterfaceInstanceData {
        let mut data = FAudioPlayerInterfaceInstanceData {
            max_plays_per_tick: if self.b_limit_plays_per_tick {
                self.max_plays_per_tick
            } else {
                0
            },
            b_stop_when_component_is_destroyed: self.b_stop_when_component_is_destroyed,
            b_only_active_during_gameplay: self.b_only_active_during_gameplay,
            ..FAudioPlayerInterfaceInstanceData::default()
        };
        self.per_instance_tick(&mut data);
        data
    }

    /// Synchronize sound asset metadata and parameter names pre-simulate (`PerInstanceTick`).
    pub fn per_instance_tick(&self, data: &mut FAudioPlayerInterfaceInstanceData) {
        data.sound_to_play = self.sound_to_play.clone();
        data.b_sound_to_play_is_looping = self.b_sound_is_looping;
        data.b_valid_one_shot_sound = self.sound_to_play.is_some()
            && (self.b_allow_looping_one_shot_sounds || !self.b_sound_is_looping);
        data.parameter_names = self.parameter_names.clone();
    }

    /// Enqueue a one-shot sound trigger from simulation (`PlayOneShotAudio`).
    pub fn play_one_shot_audio(
        &self,
        data: &FAudioPlayerInterfaceInstanceData,
        b_play: bool,
        particle: FAudioParticleData,
    ) -> bool {
        if !b_play || !data.b_valid_one_shot_sound {
            return false;
        }
        data.play_audio_queue.push(particle);
        true
    }

    /// Enqueue an initial per-particle parameter for a one-shot trigger (`SetInitial*Parameter`).
    pub fn set_initial_parameter(
        &self,
        data: &FAudioPlayerInterfaceInstanceData,
        b_set: bool,
        particle_id: i32,
        param_index: usize,
        value: ENiagaraAudioParamValue,
    ) -> bool {
        if !b_set {
            return false;
        }
        let Some(name) = data.parameter_names.get(param_index) else {
            return false;
        };
        data.initial_param_data_queue.push(FAudioInitialParamData {
            particle_id,
            param_name: name.clone(),
            value,
        });
        true
    }

    /// Start or keep alive a persistent voice, returning the assigned handle (`PlayPersistentAudio`).
    pub fn play_persistent_audio(
        &self,
        data: &FAudioPlayerInterfaceInstanceData,
        b_play: bool,
        existing_handle: i32,
        particle: FAudioParticleData,
    ) -> i32 {
        if !b_play || data.sound_to_play.is_none() {
            return 0;
        }
        let handle = if existing_handle > 0 {
            existing_handle
        } else {
            data.next_handle()
        };
        data.persistent_audio_action_queue
            .push(EPersistentAudioAction::EnsurePlaying {
                handle,
                position: particle.position,
                rotation: particle.rotation,
                volume: particle.volume,
                pitch: particle.pitch,
            });
        handle
    }

    /// Enqueue a persistent voice property or parameter update.
    pub fn enqueue_persistent_action(
        &self,
        data: &FAudioPlayerInterfaceInstanceData,
        action: EPersistentAudioAction,
    ) {
        data.persistent_audio_action_queue.push(action);
    }

    /// Drain queues on game thread post-simulate, enforcing play cap and pruning dead voices.
    pub fn per_instance_tick_post_simulate(
        &self,
        data: &mut FAudioPlayerInterfaceInstanceData,
        b_world_has_begun_play: bool,
    ) {
        data.played_one_shots.clear();
        data.stopped_persistent_handles.clear();

        if !b_world_has_begun_play && data.b_only_active_during_gameplay {
            while data.play_audio_queue.pop().is_some() {}
            while data.initial_param_data_queue.pop().is_some() {}
            while data.persistent_audio_action_queue.pop().is_some() {}
            data.persistent_audio_mapping.clear();
            return;
        }

        let mut per_particle_params: HashMap<i32, Vec<(String, ENiagaraAudioParamValue)>> =
            HashMap::new();
        while let Some(p) = data.initial_param_data_queue.pop() {
            per_particle_params
                .entry(p.particle_id)
                .or_default()
                .push((p.param_name, p.value));
        }

        if let Some(sound_name) = data.sound_to_play.clone() {
            let mut drained = Vec::new();
            while let Some(item) = data.play_audio_queue.pop() {
                drained.push(item);
                if data.max_plays_per_tick > 0 && drained.len() as i32 >= data.max_plays_per_tick {
                    while data.play_audio_queue.pop().is_some() {}
                    break;
                }
            }
            for particle in drained {
                let mut initial_params: Vec<(String, ENiagaraAudioParamValue)> = data
                    .global_initial_parameter_values
                    .iter()
                    .map(|(k, v)| (k.clone(), *v))
                    .collect();
                if let Some(local) = per_particle_params.get(&particle.particle_id) {
                    initial_params.extend(local.iter().cloned());
                }
                data.played_one_shots.push(FPlayedOneShotSound {
                    sound_name: sound_name.clone(),
                    particle,
                    initial_params,
                });
            }
        } else {
            while data.play_audio_queue.pop().is_some() {}
        }

        let mut updated_handles: HashSet<i32> = HashSet::new();
        let sound_name = data.sound_to_play.clone().unwrap_or_default();
        while let Some(action) = data.persistent_audio_action_queue.pop() {
            match action {
                EPersistentAudioAction::EnsurePlaying {
                    handle,
                    position,
                    rotation,
                    volume,
                    pitch,
                } => {
                    updated_handles.insert(handle);
                    let entry = data
                        .persistent_audio_mapping
                        .entry(handle)
                        .or_insert_with(|| FPersistentAudioVoiceState {
                            handle,
                            sound_name: sound_name.clone(),
                            position,
                            rotation,
                            volume,
                            pitch,
                            b_paused: false,
                            b_playing: true,
                            params: HashMap::new(),
                        });
                    entry.position = position;
                    entry.rotation = rotation;
                    entry.volume = volume;
                    entry.pitch = pitch;
                    entry.b_playing = true;
                }
                EPersistentAudioAction::UpdateVolume { handle, volume } => {
                    updated_handles.insert(handle);
                    if let Some(v) = data.persistent_audio_mapping.get_mut(&handle) {
                        v.volume = volume;
                    }
                }
                EPersistentAudioAction::UpdatePitch { handle, pitch } => {
                    updated_handles.insert(handle);
                    if let Some(v) = data.persistent_audio_mapping.get_mut(&handle) {
                        v.pitch = pitch;
                    }
                }
                EPersistentAudioAction::UpdateLocation { handle, position } => {
                    updated_handles.insert(handle);
                    if let Some(v) = data.persistent_audio_mapping.get_mut(&handle) {
                        v.position = position;
                    }
                }
                EPersistentAudioAction::UpdateRotation { handle, rotation } => {
                    updated_handles.insert(handle);
                    if let Some(v) = data.persistent_audio_mapping.get_mut(&handle) {
                        v.rotation = rotation;
                    }
                }
                EPersistentAudioAction::SetPaused { handle, b_paused } => {
                    updated_handles.insert(handle);
                    if let Some(v) = data.persistent_audio_mapping.get_mut(&handle) {
                        v.b_paused = b_paused;
                    }
                }
                EPersistentAudioAction::SetParameter {
                    handle,
                    param_name,
                    value,
                } => {
                    updated_handles.insert(handle);
                    if let Some(v) = data.persistent_audio_mapping.get_mut(&handle) {
                        v.params.insert(param_name, value);
                    }
                }
            }
        }

        // Stop and prune all persistent voices not refreshed this frame (dead particles or culled emitter).
        let stale: Vec<i32> = data
            .persistent_audio_mapping
            .keys()
            .copied()
            .filter(|h| !updated_handles.contains(h))
            .collect();
        for handle in stale {
            data.persistent_audio_mapping.remove(&handle);
            data.stopped_persistent_handles.push(handle);
        }
    }

    /// Stop all active persistent voices when the owning system instance is destroyed.
    pub fn destroy_per_instance_data(&self, data: &mut FAudioPlayerInterfaceInstanceData) {
        if data.b_stop_when_component_is_destroyed || data.b_sound_to_play_is_looping {
            data.stopped_persistent_handles
                .extend(data.persistent_audio_mapping.keys().copied());
            data.persistent_audio_mapping.clear();
        }
    }
}
