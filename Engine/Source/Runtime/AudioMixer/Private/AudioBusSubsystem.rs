use crate::FMixerSourceManager;
use crate::bus::FAudioBusKey;
use crate::submix::{FMixerSubmix, lock_submix};
use hashbrown::HashMap;
use signal_processing::multithreaded_patching::{FPatchInput, FPatchOutput, FPatchOutputStrongPtr};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, Weak};

/// Active audio bus metadata tracked on the game thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FActiveBusData {
    pub bus_key: FAudioBusKey,
    pub name: String,
    pub num_channels: usize,
    pub b_is_automatic: bool,
}

/// Direction of a queued patch connection targeting an audio bus.
#[derive(Clone)]
pub enum EPendingPatchVariant {
    Input(FPatchInput),
    Output(FPatchOutputStrongPtr),
}

/// Deferred patch attachment stored per sound instance until playback connects patches.
#[derive(Clone)]
pub struct FPendingConnection {
    pub patch_variant: EPendingPatchVariant,
    pub audio_bus_key: FAudioBusKey,
    pub block_size_frames: usize,
    pub num_channels: usize,
    pub b_is_automatic: bool,
}

#[derive(Default)]
struct FSoundInstanceConnections {
    pending_connections: Vec<FPendingConnection>,
}

struct FSubmixAudioBuses {
    mixer_submix: Weak<Mutex<FMixerSubmix>>,
    audio_buses: Vec<FAudioBusKey>,
}

enum EBusAction {
    Start {
        key: FAudioBusKey,
        num_channels: usize,
        b_is_automatic: bool,
    },
    Stop {
        key: FAudioBusKey,
    },
    ConnectInput {
        key: FAudioBusKey,
        num_channels: usize,
        b_is_automatic: bool,
        patch_input: FPatchInput,
    },
    ConnectOutput {
        key: FAudioBusKey,
        num_channels: usize,
        b_is_automatic: bool,
        patch_output: FPatchOutputStrongPtr,
    },
}

/// Subsystem tracking active audio buses, sound-to-bus patches, and submix-to-bus taps.
#[derive(Default)]
pub struct UAudioBusSubsystem {
    default_audio_buses: Vec<FAudioBusKey>,
    active_audio_buses_game_thread: BTreeMap<FAudioBusKey, FActiveBusData>,
    sound_instance_connection_map: Mutex<HashMap<u64, FSoundInstanceConnections>>,
    submix_audio_buses: BTreeMap<u32, FSubmixAudioBuses>,
    pending_actions: Mutex<Vec<EBusAction>>,
}

impl UAudioBusSubsystem {
    /// Create an uninitialized audio bus subsystem.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initialize default audio buses on startup and start them on the mixer.
    pub fn initialize(
        &mut self,
        default_buses: &[(FAudioBusKey, String, usize)],
        source_manager: &mut FMixerSourceManager,
    ) {
        self.init_default_audio_buses(default_buses, Some(source_manager));
    }

    /// Shut down default audio buses and clear submix bus registrations.
    pub fn deinitialize(&mut self, source_manager: &mut FMixerSourceManager) {
        self.shutdown_default_audio_buses(Some(source_manager));
        self.submix_audio_buses.clear();
    }

    /// Start an audio bus with an unnamed default descriptor.
    pub fn start_audio_bus(
        &mut self,
        audio_bus_key: FAudioBusKey,
        num_channels: usize,
        b_is_automatic: bool,
        source_manager: Option<&mut FMixerSourceManager>,
    ) {
        self.start_audio_bus_named(
            audio_bus_key,
            "",
            num_channels,
            b_is_automatic,
            source_manager,
        );
    }

    /// Start and register an audio bus on the game thread and audio render thread.
    pub fn start_audio_bus_named(
        &mut self,
        audio_bus_key: FAudioBusKey,
        audio_bus_name: &str,
        num_channels: usize,
        b_is_automatic: bool,
        source_manager: Option<&mut FMixerSourceManager>,
    ) {
        if self
            .active_audio_buses_game_thread
            .contains_key(&audio_bus_key)
        {
            return;
        }
        self.active_audio_buses_game_thread.insert(
            audio_bus_key,
            FActiveBusData {
                bus_key: audio_bus_key,
                name: audio_bus_name.to_string(),
                num_channels,
                b_is_automatic,
            },
        );
        if let Some(manager) = source_manager {
            let _ = manager.start_audio_bus(audio_bus_key, num_channels, b_is_automatic);
        } else {
            self.enqueue_action(EBusAction::Start {
                key: audio_bus_key,
                num_channels,
                b_is_automatic,
            });
        }
    }

    /// Stop an active audio bus on the game thread and queue render-thread teardown.
    pub fn stop_audio_bus(
        &mut self,
        audio_bus_key: FAudioBusKey,
        source_manager: Option<&mut FMixerSourceManager>,
    ) {
        if self
            .active_audio_buses_game_thread
            .remove(&audio_bus_key)
            .is_none()
        {
            return;
        }
        if let Some(manager) = source_manager {
            manager.stop_audio_bus(&audio_bus_key);
        } else {
            self.enqueue_action(EBusAction::Stop { key: audio_bus_key });
        }
    }

    /// Start an audio bus identified solely by UObject unique ID.
    pub fn start_audio_bus_by_id(
        &mut self,
        bus_id: u32,
        audio_bus_name: &str,
        num_channels: usize,
        b_is_automatic: bool,
        source_manager: Option<&mut FMixerSourceManager>,
    ) {
        self.start_audio_bus_named(
            FAudioBusKey::with_object_id(bus_id),
            audio_bus_name,
            num_channels,
            b_is_automatic,
            source_manager,
        );
    }

    /// Stop an audio bus identified solely by UObject unique ID.
    pub fn stop_audio_bus_by_id(
        &mut self,
        bus_id: u32,
        source_manager: Option<&mut FMixerSourceManager>,
    ) {
        self.stop_audio_bus(FAudioBusKey::with_object_id(bus_id), source_manager);
    }

    /// Report whether an audio bus key is currently registered as active.
    pub fn is_audio_bus_active(&self, audio_bus_key: FAudioBusKey) -> bool {
        self.active_audio_buses_game_thread
            .contains_key(&audio_bus_key)
    }

    /// Allocate and attach a patch input that pushes audio into the target bus.
    pub fn add_patch_input_for_audio_bus(
        &self,
        audio_bus_key: FAudioBusKey,
        frames: usize,
        channels: usize,
        gain: f32,
    ) -> FPatchInput {
        let patch_output = Self::make_patch(frames, channels, gain);
        let patch_input = FPatchInput::new(Some(Arc::clone(&patch_output)));
        self.enqueue_action(EBusAction::ConnectInput {
            key: audio_bus_key,
            num_channels: channels,
            b_is_automatic: false,
            patch_input: patch_input.clone(),
        });
        patch_input
    }

    /// Allocate and attach a patch output that reads mixed audio from the target bus.
    pub fn add_patch_output_for_audio_bus(
        &self,
        audio_bus_key: FAudioBusKey,
        frames: usize,
        channels: usize,
        gain: f32,
    ) -> FPatchOutputStrongPtr {
        let patch_output = Self::make_patch(frames, channels, gain);
        self.enqueue_action(EBusAction::ConnectOutput {
            key: audio_bus_key,
            num_channels: channels,
            b_is_automatic: false,
            patch_output: Arc::clone(&patch_output),
        });
        patch_output
    }

    /// Stage a deferred patch input connection keyed by a sound instance ID.
    pub fn add_patch_input_for_sound_and_audio_bus(
        &self,
        sound_instance_id: u64,
        audio_bus_key: FAudioBusKey,
        frames: usize,
        num_channels: usize,
        gain: f32,
    ) -> FPatchInput {
        let patch_output = Self::make_patch(frames, num_channels, gain);
        let patch_input = FPatchInput::new(Some(Arc::clone(&patch_output)));
        self.add_pending_connection(
            sound_instance_id,
            FPendingConnection {
                patch_variant: EPendingPatchVariant::Input(patch_input.clone()),
                audio_bus_key,
                block_size_frames: frames,
                num_channels,
                b_is_automatic: false,
            },
        );
        patch_input
    }

    /// Stage a deferred patch output connection keyed by a sound instance ID.
    pub fn add_patch_output_for_sound_and_audio_bus(
        &self,
        sound_instance_id: u64,
        audio_bus_key: FAudioBusKey,
        frames: usize,
        num_channels: usize,
        gain: f32,
    ) -> FPatchOutputStrongPtr {
        let patch_output = Self::make_patch(frames, num_channels, gain);
        self.add_pending_connection(
            sound_instance_id,
            FPendingConnection {
                patch_variant: EPendingPatchVariant::Output(Arc::clone(&patch_output)),
                audio_bus_key,
                block_size_frames: frames,
                num_channels,
                b_is_automatic: false,
            },
        );
        patch_output
    }

    /// Connect all deferred patches associated with a sound instance to the mixer.
    pub fn connect_patches(
        &self,
        sound_instance_id: u64,
        source_manager: &mut FMixerSourceManager,
    ) {
        let pending = self.extract_pending_connections_if_ready(sound_instance_id);
        for connection in pending {
            match connection.patch_variant {
                EPendingPatchVariant::Input(patch_input) => {
                    source_manager.add_pending_audio_bus_connection_input(
                        connection.audio_bus_key,
                        connection.num_channels,
                        connection.b_is_automatic,
                        patch_input,
                    );
                }
                EPendingPatchVariant::Output(patch_output) => {
                    source_manager.add_pending_audio_bus_connection_output(
                        connection.audio_bus_key,
                        connection.num_channels,
                        connection.b_is_automatic,
                        patch_output,
                    );
                }
            }
        }
    }

    /// Discard pending connections belonging to a destroyed sound instance.
    pub fn remove_sound(&self, sound_instance_id: u64) {
        let mut map = self
            .sound_instance_connection_map
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        map.remove(&sound_instance_id);
    }

    /// Synchronize configured default audio buses, stopping stale defaults.
    pub fn init_default_audio_buses(
        &mut self,
        default_buses: &[(FAudioBusKey, String, usize)],
        mut source_manager: Option<&mut FMixerSourceManager>,
    ) {
        let mut stale = std::mem::take(&mut self.default_audio_buses);
        for (bus_key, name, num_channels) in default_buses {
            let mgr_reborrow = source_manager.as_deref_mut();
            self.start_audio_bus_named(*bus_key, name, *num_channels, false, mgr_reborrow);
            if !self.default_audio_buses.contains(bus_key) {
                self.default_audio_buses.push(*bus_key);
            }
            if let Some(pos) = stale.iter().position(|k| k == bus_key) {
                stale.swap_remove(pos);
            }
        }
        for stale_key in stale {
            let mgr_reborrow = source_manager.as_deref_mut();
            self.stop_audio_bus(stale_key, mgr_reborrow);
        }
    }

    /// Stop all configured default audio buses.
    pub fn shutdown_default_audio_buses(
        &mut self,
        mut source_manager: Option<&mut FMixerSourceManager>,
    ) {
        let keys = std::mem::take(&mut self.default_audio_buses);
        for key in keys {
            let mgr_reborrow = source_manager.as_deref_mut();
            self.stop_audio_bus(key, mgr_reborrow);
        }
    }

    /// Route a submix's mixed output to an audio bus via a multithreaded patch input.
    pub fn register_audio_bus_to_submix(
        &mut self,
        submix: &Arc<Mutex<FMixerSubmix>>,
        bus_key: FAudioBusKey,
        output_frames: usize,
        bus_channels: usize,
    ) {
        let submix_id = lock_submix(submix).get_id();
        let patch_input =
            self.add_patch_input_for_audio_bus(bus_key, output_frames, bus_channels, 1.0);
        lock_submix(submix).register_audio_bus(bus_key, patch_input);
        self.update_submix_audio_buses(submix_id, submix, bus_key, true);
    }

    /// Stop routing a submix's mixed output to the specified audio bus.
    pub fn unregister_audio_bus_from_submix(
        &mut self,
        submix: &Arc<Mutex<FMixerSubmix>>,
        bus_key: FAudioBusKey,
    ) {
        let submix_id = lock_submix(submix).get_id();
        lock_submix(submix).unregister_audio_bus(&bus_key);
        self.update_submix_audio_buses(submix_id, submix, bus_key, false);
    }

    /// Return currently registered audio bus keys for a live submix in registration order.
    pub fn get_submix_audio_buses(&self, submix: &Arc<Mutex<FMixerSubmix>>) -> Vec<FAudioBusKey> {
        let submix_id = lock_submix(submix).get_id();
        let Some(registered) = self.submix_audio_buses.get(&submix_id) else {
            return Vec::new();
        };
        let Some(live) = registered.mixer_submix.upgrade() else {
            return Vec::new();
        };
        if !Arc::ptr_eq(&live, submix) {
            return Vec::new();
        }
        registered.audio_buses.clone()
    }

    /// Flush queued audio-thread bus commands onto `FMixerSourceManager`.
    pub fn flush_pending_actions(&self, source_manager: &mut FMixerSourceManager) {
        let actions = {
            let mut queue = self
                .pending_actions
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            std::mem::take(&mut *queue)
        };
        for action in actions {
            match action {
                EBusAction::Start {
                    key,
                    num_channels,
                    b_is_automatic,
                } => {
                    let _ = source_manager.start_audio_bus(key, num_channels, b_is_automatic);
                }
                EBusAction::Stop { key } => {
                    source_manager.stop_audio_bus(&key);
                }
                EBusAction::ConnectInput {
                    key,
                    num_channels,
                    b_is_automatic,
                    patch_input,
                } => {
                    source_manager.add_pending_audio_bus_connection_input(
                        key,
                        num_channels,
                        b_is_automatic,
                        patch_input,
                    );
                }
                EBusAction::ConnectOutput {
                    key,
                    num_channels,
                    b_is_automatic,
                    patch_output,
                } => {
                    source_manager.add_pending_audio_bus_connection_output(
                        key,
                        num_channels,
                        b_is_automatic,
                        patch_output,
                    );
                }
            }
        }
    }

    /// Return active game-thread bus count.
    pub fn get_active_bus_count(&self) -> usize {
        self.active_audio_buses_game_thread.len()
    }

    /// Allocate a patch buffer mirroring `FMixerDevice::MakePatch`.
    fn make_patch(frames: usize, channels: usize, gain: f32) -> FPatchOutputStrongPtr {
        let max_latency_samples = (frames * channels * 2).max(1) as i32;
        Arc::new(FPatchOutput::new(max_latency_samples, gain))
    }

    /// Queue a render-thread action when a direct source manager reference is unavailable.
    fn enqueue_action(&self, action: EBusAction) {
        self.pending_actions
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(action);
    }

    /// Store one pending connection for later resolution by `connect_patches`.
    fn add_pending_connection(
        &self,
        sound_instance_id: u64,
        pending_connection: FPendingConnection,
    ) {
        let mut map = self
            .sound_instance_connection_map
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        map.entry(sound_instance_id)
            .or_default()
            .pending_connections
            .push(pending_connection);
    }

    /// Drain pending connections for `sound_instance_id` if present.
    fn extract_pending_connections_if_ready(
        &self,
        sound_instance_id: u64,
    ) -> Vec<FPendingConnection> {
        let mut map = self
            .sound_instance_connection_map
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let Some(entry) = map.get_mut(&sound_instance_id) else {
            return Vec::new();
        };
        std::mem::take(&mut entry.pending_connections)
    }

    /// Maintain editor/game-thread bookkeeping of buses attached to each submix.
    fn update_submix_audio_buses(
        &mut self,
        submix_id: u32,
        submix: &Arc<Mutex<FMixerSubmix>>,
        bus_key: FAudioBusKey,
        b_registered: bool,
    ) {
        if b_registered {
            self.submix_audio_buses
                .retain(|_, entry| entry.mixer_submix.strong_count() > 0);
            let entry =
                self.submix_audio_buses
                    .entry(submix_id)
                    .or_insert_with(|| FSubmixAudioBuses {
                        mixer_submix: Arc::downgrade(submix),
                        audio_buses: Vec::new(),
                    });
            let matches_instance = entry
                .mixer_submix
                .upgrade()
                .is_some_and(|live| Arc::ptr_eq(&live, submix));
            if !matches_instance {
                entry.mixer_submix = Arc::downgrade(submix);
                entry.audio_buses.clear();
            }
            if !entry.audio_buses.contains(&bus_key) {
                entry.audio_buses.push(bus_key);
            }
        } else if let Some(entry) = self.submix_audio_buses.get_mut(&submix_id)
            && let Some(pos) = entry.audio_buses.iter().position(|k| *k == bus_key)
        {
            entry.audio_buses.remove(pos);
        }
    }
}
