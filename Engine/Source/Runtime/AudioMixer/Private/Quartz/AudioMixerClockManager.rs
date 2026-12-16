use crate::FMixerSourceManager;
use crate::audio_mixer_clock::{FQuartzClock, FQuartzClockProxy};
use crate::quartz_metronome;
use crate::quartz_quantized_commands::{
    FQuartLatencyTracker, FQuartzCommandEffect, FQuartzQuantizedCommand,
    FQuartzQuantizedCommandHandle, FQuartzQuantizedCommandInitInfo,
};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Mutex};

type ManagerRenderCmd = Box<dyn FnOnce(&FQuartzClockManager) + Send>;

/// Owns, updates, and synchronizes all active Quartz clocks for an engine or headless context.
pub struct FQuartzClockManager {
    has_audio_device: bool,
    sample_rate: f32,
    active_clocks: Mutex<Vec<Arc<Mutex<FQuartzClock>>>>,
    pending_render_commands: Mutex<VecDeque<ManagerRenderCmd>>,
    last_clock_ticked_index: AtomicI32,
    last_update_size_in_frames: AtomicI32,
    latency_tracker: Mutex<FQuartLatencyTracker>,
}

impl Default for FQuartzClockManager {
    /// Construct a headless clock manager using UE's default 100 kHz sample rate.
    fn default() -> Self {
        Self::new()
    }
}

impl FQuartzClockManager {
    /// Construct a headless clock manager not attached to an audio device.
    pub fn new() -> Self {
        Self::create(false, quartz_metronome::HEADLESS_CLOCK_SAMPLE_RATE as f32)
    }

    /// Construct an audio-device-backed clock manager running at `sample_rate`.
    pub fn with_audio_device(sample_rate: f32) -> Self {
        Self::create(true, sample_rate.max(1.0))
    }

    /// Initialize internal clock collections and atomic tick tracking state.
    fn create(has_audio_device: bool, sample_rate: f32) -> Self {
        Self {
            has_audio_device,
            sample_rate,
            active_clocks: Mutex::new(Vec::new()),
            pending_render_commands: Mutex::new(VecDeque::new()),
            last_clock_ticked_index: AtomicI32::new(0),
            last_update_size_in_frames: AtomicI32::new(0),
            latency_tracker: Mutex::new(FQuartLatencyTracker::default()),
        }
    }

    /// Return whether this manager drives clocks through a live audio device.
    pub fn has_mixer_device(&self) -> bool {
        self.has_audio_device
    }

    /// Return the manager's configured audio sample rate.
    pub fn get_sample_rate(&self) -> f32 {
        self.sample_rate
    }

    /// Update sample rate on this manager and propagate it to active clocks.
    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate.max(1.0);
        let clocks = self.snapshot_clocks();
        for clock in clocks {
            clock
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .set_sample_rate(self.sample_rate);
        }
    }

    /// Return the current number of active clocks owned by this manager.
    pub fn get_num_clocks(&self) -> usize {
        self.active_clocks
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .len()
    }

    /// Record one message propagation latency sample in milliseconds.
    pub fn push_latency_tracker_result(&self, result_ms: f64) {
        self.latency_tracker
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push_latency_tracker_result(result_ms);
    }

    /// Return lifetime average command delivery latency in milliseconds.
    pub fn get_lifetime_average_latency(&self) -> f32 {
        self.latency_tracker
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get_lifetime_average_latency()
    }

    /// Return minimum recorded command delivery latency in milliseconds.
    pub fn get_min_latency(&self) -> f32 {
        self.latency_tracker
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get_min_latency()
    }

    /// Return maximum recorded command delivery latency in milliseconds.
    pub fn get_max_latency(&self) -> f32 {
        self.latency_tracker
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get_max_latency()
    }

    /// Advance all clocks on the audio render thread without an attached source manager.
    pub fn update(&mut self, num_frames_until_next_update: i32) {
        self.last_update_size_in_frames
            .store(num_frames_until_next_update, Ordering::SeqCst);
        self.tick_clocks(num_frames_until_next_update, None);
    }

    /// Advance all clocks and apply quantized voice actions to `source_manager`.
    pub fn update_with_source_manager(
        &mut self,
        num_frames_until_next_update: i32,
        source_manager: &mut FMixerSourceManager,
    ) {
        self.last_update_size_in_frames
            .store(num_frames_until_next_update, Ordering::SeqCst);
        self.tick_clocks(num_frames_until_next_update, Some(source_manager));
    }

    /// Tick a single named clock by `num_frames_to_advance` frames.
    pub fn update_clock(&self, clock_to_advance: &str, num_frames_to_advance: i32) {
        let Some(clock_arc) = self.find_clock(clock_to_advance) else {
            return;
        };
        let effects = clock_arc
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .tick_with_effects(num_frames_to_advance);
        self.apply_effects_without_sources(effects, &mut None);
    }

    /// Advance all managed clocks by a game-thread delta in headless mode.
    pub fn low_resolution_update(&self, delta_time_seconds: f32) {
        self.pump_render_commands();
        let clocks = self.snapshot_clocks();
        for clock_arc in clocks {
            let effects = clock_arc
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .low_resolution_tick(delta_time_seconds);
            self.apply_effects_without_sources(effects, &mut None);
        }
    }

    /// Create a new clock or return an existing proxy (optionally updating settings).
    pub fn get_or_create_clock(
        &self,
        clock_name: &str,
        settings: &quartz_metronome::FQuartzClockSettings,
        b_override_if_exists: bool,
    ) -> FQuartzClockProxy {
        if let Some(existing) = self.find_clock(clock_name) {
            let mut guard = existing.lock().unwrap_or_else(|p| p.into_inner());
            if b_override_if_exists && !guard.does_match_settings(settings) {
                guard.change_time_signature_with_overrides(
                    settings.time_signature,
                    settings.pulse_overrides.clone(),
                );
            }
            return guard.create_proxy();
        }
        let clock = FQuartzClock::with_settings(clock_name, settings, self.sample_rate);
        let proxy = clock.create_proxy();
        let mut guard = self.active_clocks.lock().unwrap_or_else(|p| p.into_inner());
        guard.push(Arc::new(Mutex::new(clock)));
        proxy
    }

    /// Look up a proxy to an existing named clock or return an empty proxy if absent.
    pub fn get_clock(&self, clock_name: &str) -> FQuartzClockProxy {
        match self.find_clock(clock_name) {
            Some(clock) => clock
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .create_proxy(),
            None => FQuartzClockProxy::default(),
        }
    }

    /// Return whether a clock with `clock_name` currently exists in this manager.
    pub fn does_clock_exist(&self, clock_name: &str) -> bool {
        self.find_clock(clock_name).is_some()
    }

    /// Return whether `clock_name` exists and is actively running.
    pub fn is_clock_running(&self, clock_name: &str) -> bool {
        self.find_clock(clock_name)
            .map(|c| c.lock().unwrap_or_else(|p| p.into_inner()).is_running())
            .unwrap_or(false)
    }

    /// Return duration in seconds of `multiplier` units of `quantization`, or `-1.0` if missing.
    pub fn get_duration_of_quantization_type_in_seconds(
        &self,
        clock_name: &str,
        quantization: quartz_metronome::EQuartzCommandQuantization,
        multiplier: f32,
    ) -> f32 {
        match self.find_clock(clock_name) {
            Some(clock) => clock
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .get_duration_of_quantization_type_in_seconds(quantization, multiplier),
            None => -1.0,
        }
    }

    /// Return the current transport timestamp for `clock_name`, or zero if absent.
    pub fn get_current_timestamp(
        &self,
        clock_name: &str,
    ) -> quartz_metronome::FQuartzTransportTimeStamp {
        self.find_clock(clock_name)
            .map(|c| {
                c.lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .get_current_timestamp()
            })
            .unwrap_or_default()
    }

    /// Return estimated run time in seconds for `clock_name`, or `-1.0` if absent.
    pub fn get_estimated_run_time(&self, clock_name: &str) -> f32 {
        self.find_clock(clock_name)
            .map(|c| {
                c.lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .get_estimated_run_time()
            })
            .unwrap_or(-1.0)
    }

    /// Remove an existing clock synchronously or queued for the next render update.
    pub fn remove_clock(&self, name: &str, b_force_synchronous: bool) {
        if !b_force_synchronous && self.has_audio_device {
            let owned = name.to_string();
            self.enqueue_render_command(Box::new(move |mgr| mgr.remove_clock_sync(&owned)));
            return;
        }
        self.remove_clock_sync(name);
    }

    /// Remove and shut down `name` immediately from the active clock array.
    fn remove_clock_sync(&self, name: &str) {
        let removed: Vec<Arc<Mutex<FQuartzClock>>> = {
            let mut guard = self.active_clocks.lock().unwrap_or_else(|p| p.into_inner());
            let mut extracted = Vec::new();
            let mut idx = guard.len();
            while idx > 0 {
                idx -= 1;
                let matches = guard[idx]
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .get_name()
                    == name;
                if matches {
                    extracted.push(guard.swap_remove(idx));
                }
            }
            extracted
        };
        for clock in removed {
            clock.lock().unwrap_or_else(|p| p.into_inner()).shutdown();
        }
    }

    /// Return the active tick rate for `name`, or the default rate if absent.
    pub fn get_tick_rate_for_clock(&self, name: &str) -> quartz_metronome::FQuartzClockTickRate {
        self.find_clock(name)
            .map(|c| c.lock().unwrap_or_else(|p| p.into_inner()).get_tick_rate())
            .unwrap_or_default()
    }

    /// Schedule or immediately apply a tick rate change on `name`.
    pub fn set_tick_rate_for_clock(
        &self,
        new_tick_rate: quartz_metronome::FQuartzClockTickRate,
        name: &str,
    ) {
        if let Some(clock) = self.find_clock(name) {
            clock
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .change_tick_rate(new_tick_rate, 0);
        }
    }

    /// Resume a named clock after `num_frames_to_delay_start` delay frames.
    pub fn resume_clock(&self, name: &str, num_frames_to_delay_start: i32) {
        if let Some(clock) = self.find_clock(name) {
            let mut guard = clock.lock().unwrap_or_else(|p| p.into_inner());
            guard.add_to_tick_delay(num_frames_to_delay_start);
            guard.resume();
        }
    }

    /// Stop a named clock and optionally cancel all pending events.
    pub fn stop_clock(&self, name: &str, cancel_pending_events: bool) {
        if let Some(clock) = self.find_clock(name) {
            clock
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .stop(cancel_pending_events);
        }
    }

    /// Pause a named clock without resetting transport.
    pub fn pause_clock(&self, name: &str) {
        if let Some(clock) = self.find_clock(name) {
            clock.lock().unwrap_or_else(|p| p.into_inner()).pause();
        }
    }

    /// Remove all clocks except device clocks configured to ignore level flush.
    pub fn flush(&self) {
        let mut guard = self.active_clocks.lock().unwrap_or_else(|p| p.into_inner());
        let mut idx = guard.len();
        while idx > 0 {
            idx -= 1;
            let keep = self.has_audio_device
                && guard[idx]
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .ignores_flush();
            if !keep {
                let dropped = guard.swap_remove(idx);
                dropped.lock().unwrap_or_else(|p| p.into_inner()).shutdown();
            }
        }
    }

    /// Shut down and drop all active clocks.
    pub fn shutdown(&self) {
        let clocks: Vec<Arc<Mutex<FQuartzClock>>> = {
            let mut guard = self.active_clocks.lock().unwrap_or_else(|p| p.into_inner());
            guard.drain(..).collect()
        };
        for clock in clocks {
            clock.lock().unwrap_or_else(|p| p.into_inner()).shutdown();
        }
    }

    /// Queue a quantized command onto its target clock and return its handle and immediate effects.
    pub fn add_command_to_clock(
        &self,
        init_info: &mut FQuartzQuantizedCommandInitInfo,
    ) -> (FQuartzQuantizedCommandHandle, Vec<FQuartzCommandEffect>) {
        let Some(cmd_arc) = init_info.quantized_command.as_ref().map(Arc::clone) else {
            return (FQuartzQuantizedCommandHandle::default(), Vec::new());
        };
        let requires_device = cmd_arc
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .requires_audio_device();
        if !self.has_audio_device && requires_device {
            let effects = cmd_arc.lock().unwrap_or_else(|p| p.into_inner()).cancel();
            return (FQuartzQuantizedCommandHandle::default(), effects);
        }
        let Some(clock_arc) = self.find_clock(&init_info.clock_name) else {
            return (FQuartzQuantizedCommandHandle::default(), Vec::new());
        };
        let (latency_ms, effects) = clock_arc
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .add_quantized_init_info(init_info, self.has_audio_device);
        self.push_latency_tracker_result(latency_ms);
        let handle = FQuartzQuantizedCommandHandle {
            owning_clock_name: init_info.clock_name.clone(),
            command_ptr: Some(cmd_arc),
            has_mixer_device: self.has_audio_device,
        };
        (handle, effects)
    }

    /// Subscribe a queue to a single quantization boundary on `clock_name`.
    pub fn subscribe_to_time_division(
        &self,
        clock_name: &str,
        queue: quartz_metronome::MetronomeCommandQueuePtr,
        quantization: quartz_metronome::EQuartzCommandQuantization,
    ) {
        if let Some(clock) = self.find_clock(clock_name) {
            clock
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .subscribe_to_time_division(queue, quantization);
        }
    }

    /// Subscribe a queue to all quantization boundaries on `clock_name`.
    pub fn subscribe_to_all_time_divisions(
        &self,
        clock_name: &str,
        queue: quartz_metronome::MetronomeCommandQueuePtr,
    ) {
        if let Some(clock) = self.find_clock(clock_name) {
            clock
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .subscribe_to_all_time_divisions(queue);
        }
    }

    /// Unsubscribe a queue from a single quantization boundary on `clock_name`.
    pub fn unsubscribe_from_time_division(
        &self,
        clock_name: &str,
        queue: &quartz_metronome::MetronomeCommandQueuePtr,
        quantization: quartz_metronome::EQuartzCommandQuantization,
    ) {
        if let Some(clock) = self.find_clock(clock_name) {
            clock
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .unsubscribe_from_time_division(queue, quantization);
        }
    }

    /// Unsubscribe a queue from all quantization boundaries on `clock_name`.
    pub fn unsubscribe_from_all_time_divisions(
        &self,
        clock_name: &str,
        queue: &quartz_metronome::MetronomeCommandQueuePtr,
    ) {
        if let Some(clock) = self.find_clock(clock_name) {
            clock
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .unsubscribe_from_all_time_divisions(queue);
        }
    }

    /// Cancel a previously queued command on `owning_clock_name`.
    pub fn cancel_command_on_clock(
        &self,
        owning_clock_name: &str,
        command_ptr: &Arc<Mutex<FQuartzQuantizedCommand>>,
    ) -> (bool, Vec<FQuartzCommandEffect>) {
        let Some(clock) = self.find_clock(owning_clock_name) else {
            return (false, Vec::new());
        };
        clock
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .cancel_quantized_command(command_ptr)
    }

    /// Return whether `clock_name` has already been ticked during the active update pass.
    pub fn has_clock_been_ticked_this_update(&self, clock_name: &str) -> bool {
        let ticked_count = self.last_clock_ticked_index.load(Ordering::SeqCst);
        let clocks = self.snapshot_clocks();
        for (idx, clock) in clocks.iter().enumerate() {
            if clock.lock().unwrap_or_else(|p| p.into_inner()).get_name() == clock_name {
                return (idx as i32) < ticked_count;
            }
        }
        false
    }

    /// Return the frame count passed to the most recent `update` call.
    pub fn get_last_update_size_in_frames(&self) -> i32 {
        self.last_update_size_in_frames.load(Ordering::SeqCst)
    }

    /// Run one full tick pass across all active clocks while applying cross-clock and source effects.
    fn tick_clocks(
        &self,
        num_frames_to_tick: i32,
        mut source_manager: Option<&mut FMixerSourceManager>,
    ) {
        self.pump_render_commands();
        let clocks = self.snapshot_clocks();
        self.last_clock_ticked_index.store(0, Ordering::SeqCst);
        for clock_arc in clocks {
            let effects = clock_arc
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .tick_with_effects(num_frames_to_tick);
            self.last_clock_ticked_index.fetch_add(1, Ordering::SeqCst);
            self.apply_effects_without_sources(effects, &mut source_manager);
        }
        self.last_clock_ticked_index.store(0, Ordering::SeqCst);
    }

    /// Apply cross-clock and source-manager effects emitted by ticking a clock.
    fn apply_effects_without_sources(
        &self,
        effects: Vec<FQuartzCommandEffect>,
        source_manager: &mut Option<&mut FMixerSourceManager>,
    ) {
        for effect in effects {
            match effect {
                FQuartzCommandEffect::PauseSource(source_id) => {
                    if let Some(sm) = source_manager.as_deref_mut() {
                        sm.pause_sound_for_quantization_command(source_id);
                    }
                }
                FQuartzCommandEffect::StartSource {
                    source_id,
                    sub_buffer_delay_frames,
                } => {
                    if let Some(sm) = source_manager.as_deref_mut() {
                        sm.set_sub_buffer_delay_for_sound(source_id, sub_buffer_delay_frames);
                        sm.unpause_sound_for_quantization_command(source_id);
                    }
                }
                FQuartzCommandEffect::CancelSource(source_id) => {
                    if let Some(sm) = source_manager.as_deref_mut() {
                        sm.unpause_sound_for_quantization_command(source_id);
                        sm.cancel_quantized_sound(source_id);
                    }
                }
                FQuartzCommandEffect::StartOtherClock {
                    other_clock_name,
                    num_frames_left,
                } if !self.is_clock_running(&other_clock_name) => {
                    self.resume_clock(&other_clock_name, num_frames_left);
                    if self.has_clock_been_ticked_this_update(&other_clock_name)
                        && let Some(other) = self.find_clock(&other_clock_name)
                    {
                        let follow_up = other
                            .lock()
                            .unwrap_or_else(|p| p.into_inner())
                            .tick_with_effects(self.get_last_update_size_in_frames());
                        self.apply_effects_without_sources(follow_up, source_manager);
                    }
                }
                _ => {}
            }
        }
    }

    /// Enqueue a deferred render-thread command.
    fn enqueue_render_command(&self, cmd: ManagerRenderCmd) {
        let mut guard = self
            .pending_render_commands
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        guard.push_back(cmd);
    }

    /// Drain and run all queued render-thread manager commands.
    fn pump_render_commands(&self) {
        let commands: Vec<ManagerRenderCmd> = {
            let mut guard = self
                .pending_render_commands
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            guard.drain(..).collect()
        };
        for cmd in commands {
            cmd(self);
        }
    }

    /// Clone strong clock pointers before iterating so ticks avoid holding the registry lock.
    fn snapshot_clocks(&self) -> Vec<Arc<Mutex<FQuartzClock>>> {
        self.active_clocks
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }

    /// Find an active clock handle by exact name.
    fn find_clock(&self, name: &str) -> Option<Arc<Mutex<FQuartzClock>>> {
        let guard = self.active_clocks.lock().unwrap_or_else(|p| p.into_inner());
        guard
            .iter()
            .find(|c| c.lock().unwrap_or_else(|p| p.into_inner()).get_name() == name)
            .cloned()
    }
}

/// Persistent Quartz subsystem state retained across world reloads on an audio device.
#[derive(Default)]
pub struct FPersistentQuartzSubsystemData {
    pub subsystem_clock_manager: FQuartzClockManager,
    pub active_external_clock_proxies: Vec<FQuartzClockProxy>,
    pub active_audio_mixer_clock_proxies: Vec<FQuartzClockProxy>,
}
