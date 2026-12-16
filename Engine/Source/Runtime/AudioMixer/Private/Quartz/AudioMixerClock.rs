use crate::quartz_metronome::NUM_QUARTZ_QUANTIZATIONS;
use crate::quartz_metronome::{
    EQuartzCommandQuantization, FQuartzMetronome, FQuartzPulseOverrideStep,
    FQuartzQuantizationBoundary, MetronomeCommandQueuePtr,
};
use crate::quartz_quantized_commands::{
    FQuartzCommandEffect, FQuartzGameThreadSubscriber, FQuartzQuantizedCommand,
    FQuartzQuantizedCommandInitInfo, FQuartzQuantizedRequestData,
};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, Weak};
use std::time::Instant;

pub use crate::quartz_metronome::{
    FQuartzClockSettings, FQuartzClockTickRate, FQuartzTimeSignature, FQuartzTransportTimeStamp,
};

pub type FClockCommandFn = Box<dyn FnOnce(&mut FQuartzClock) + Send>;

/// Lock-free-style command queue pumped at the start of every `FQuartzClock` tick.
pub type FQuartzClockCommandQueue = Arc<Mutex<VecDeque<FClockCommandFn>>>;
pub type FQuartzClockCommandQueueWeak = Weak<Mutex<VecDeque<FClockCommandFn>>>;

/// Pending quantized command entry waiting on its countdown deadline in frames.
#[derive(Clone, Debug)]
struct PendingCommand {
    command: Arc<Mutex<FQuartzQuantizedCommand>>,
    num_frames_until_exec: i32,
}

/// Thread-safe cached snapshot published at the end of every clock tick for proxy readers.
#[derive(Clone, Debug)]
pub struct FQuartzClockState {
    pub tick_rate: FQuartzClockTickRate,
    pub sample_rate: f64,
    pub time_stamp: FQuartzTransportTimeStamp,
    pub run_time_in_seconds: f32,
    pub is_running: bool,
    pub musical_duration_phases: [f32; NUM_QUARTZ_QUANTIZATIONS],
    pub musical_duration_phase_deltas: [f32; NUM_QUARTZ_QUANTIZATIONS],
    pub last_tick_instant: Option<Instant>,
    pub last_tick_delta_secs: f64,
}

impl Default for FQuartzClockState {
    /// Construct an empty stopped cached clock state.
    fn default() -> Self {
        Self {
            tick_rate: FQuartzClockTickRate::default(),
            sample_rate: 44_100.0,
            time_stamp: FQuartzTransportTimeStamp::default(),
            run_time_in_seconds: 0.0,
            is_running: false,
            musical_duration_phases: [0.0; NUM_QUARTZ_QUANTIZATIONS],
            musical_duration_phase_deltas: [0.0; NUM_QUARTZ_QUANTIZATIONS],
            last_tick_instant: None,
            last_tick_delta_secs: 0.0,
        }
    }
}

/// Thread-safe handle allowing game-thread callers to query state and enqueue clock commands.
#[derive(Clone, Debug, Default)]
pub struct FQuartzClockProxy {
    clock_id: String,
    shared_queue: FQuartzClockCommandQueueWeak,
    cached_state: Weak<Mutex<FQuartzClockState>>,
}

impl PartialEq<str> for FQuartzClockProxy {
    /// Match a proxy against a clock name string.
    fn eq(&self, other: &str) -> bool {
        self.clock_id == other
    }
}

impl FQuartzClockProxy {
    /// Construct an unconnected named proxy matching UE `FQuartzClockProxy(FName)`.
    pub fn from_name(clock_name: &str) -> Self {
        Self {
            clock_id: clock_name.to_string(),
            shared_queue: Weak::new(),
            cached_state: Weak::new(),
        }
    }

    /// Construct a connected proxy referencing a live `FQuartzClock`.
    pub fn from_clock(clock: &FQuartzClock) -> Self {
        Self {
            clock_id: clock.name.clone(),
            shared_queue: Arc::downgrade(&clock.pre_tick_commands),
            cached_state: Arc::downgrade(&clock.cached_state),
        }
    }

    /// Return the target clock name.
    pub fn get_clock_name(&self) -> &str {
        &self.clock_id
    }

    /// Return whether the referenced clock queue is still alive.
    pub fn is_valid(&self) -> bool {
        self.shared_queue.upgrade().is_some()
    }

    /// Return whether the underlying clock still exists (`IsValid`).
    pub fn does_clock_exist(&self) -> bool {
        self.is_valid()
    }

    /// Return whether the cached clock state reports running transport.
    pub fn is_clock_running(&self) -> bool {
        self.with_state(|s| s.is_running).unwrap_or(false)
    }

    /// Return the cached tick rate of the underlying clock.
    pub fn get_tick_rate(&self) -> FQuartzClockTickRate {
        self.with_state(|s| s.tick_rate).unwrap_or_default()
    }

    /// Return the cached sample rate of the underlying clock.
    pub fn get_sample_rate(&self) -> f64 {
        self.with_state(|s| s.sample_rate).unwrap_or(44_100.0)
    }

    /// Return estimated run time in seconds from the cached clock snapshot.
    pub fn get_estimated_clock_run_time_seconds(&self) -> f32 {
        self.with_state(|s| s.run_time_in_seconds).unwrap_or(0.0)
    }

    /// Return the latest cached transport timestamp.
    pub fn get_current_clock_timestamp(&self) -> FQuartzTransportTimeStamp {
        self.with_state(|s| s.time_stamp).unwrap_or_default()
    }

    /// Return the duration in seconds of `multiplier` units of `quantization`.
    pub fn get_duration_of_quantization_type_in_seconds(
        &self,
        quantization: EQuartzCommandQuantization,
        multiplier: f32,
    ) -> f32 {
        self.with_state(|s| {
            compute_quantization_duration_seconds(
                &s.tick_rate,
                s.sample_rate,
                quantization,
                multiplier,
            )
        })
        .unwrap_or(0.0)
    }

    /// Estimate fractional beat progress `[0, 1)` interpolating since the last audio tick.
    pub fn get_beat_progress_percent(&self, quantization: EQuartzCommandQuantization) -> f32 {
        let Some(slot) = quantization.as_index() else {
            return 0.0;
        };
        self.with_state(|s| {
            let phase = s.musical_duration_phases[slot];
            let delta = s.musical_duration_phase_deltas[slot];
            let Some(last) = s.last_tick_instant else {
                return phase;
            };
            if s.last_tick_delta_secs <= 1.0e-9 {
                return phase;
            }
            let ratio = (last.elapsed().as_secs_f64() / s.last_tick_delta_secs) as f32;
            phase + delta * ratio
        })
        .unwrap_or(0.0)
    }

    /// Enqueue a closure to execute at the top of the clock's next tick; returns false if gone.
    pub fn send_command_to_clock(&self, command: FClockCommandFn) -> bool {
        let Some(queue) = self.shared_queue.upgrade() else {
            return false;
        };
        let mut guard = queue.lock().unwrap_or_else(|p| p.into_inner());
        guard.push_back(command);
        true
    }

    /// Read the cached state snapshot under an unpoisoned mutex lock.
    fn with_state<T>(&self, reader: impl FnOnce(&FQuartzClockState) -> T) -> Option<T> {
        let state = self.cached_state.upgrade()?;
        let guard = state.lock().unwrap_or_else(|p| p.into_inner());
        Some(reader(&guard))
    }
}

/// Sample-accurate Quartz clock scheduling quantized commands over a musical metronome.
pub struct FQuartzClock {
    pub name: String,
    pub tick_rate: FQuartzClockTickRate,
    pub time_signature: FQuartzTimeSignature,
    pub sample_rate: f32,
    pub b_is_running: bool,
    pub b_is_paused: bool,
    pub b_shutdown: bool,
    pub run_time_seconds: f64,
    pub beat_count: f64,
    pub timestamp: FQuartzTransportTimeStamp,
    pub pending_event_count: usize,
    pub tick_delay_frames: i32,
    metronome: FQuartzMetronome,
    pre_tick_commands: FQuartzClockCommandQueue,
    clock_altering_pending_commands: Vec<PendingCommand>,
    pending_commands: Vec<PendingCommand>,
    cached_state: Arc<Mutex<FQuartzClockState>>,
    thread_latency_ms: f32,
    b_ignores_flush: bool,
    b_legacy_transport: bool,
    pending_external_effects: Vec<FQuartzCommandEffect>,
}

impl std::fmt::Debug for FQuartzClock {
    /// Format core transport diagnostics for the clock.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FQuartzClock")
            .field("name", &self.name)
            .field("b_is_running", &self.b_is_running)
            .field("sample_rate", &self.sample_rate)
            .finish()
    }
}

impl FQuartzClock {
    /// Create a running transport clock compatible with legacy unit callers.
    pub fn new(
        name: &str,
        tick_rate: FQuartzClockTickRate,
        time_signature: FQuartzTimeSignature,
        sample_rate: f32,
    ) -> Self {
        let sr = sample_rate.max(1.0);
        let mut metronome = FQuartzMetronome::new(name, time_signature, Vec::new(), sr as f64);
        metronome.set_tick_rate(tick_rate, 0);
        let settings = FQuartzClockSettings {
            time_signature,
            b_ignore_level_change: false,
            pulse_overrides: Vec::new(),
        };
        let mut clock = Self::build_inner(name, tick_rate, &settings, sr, metronome, (true, true));
        clock.update_timestamp();
        clock.update_cached_state();
        clock
    }

    /// Construct a stopped UE 6 `FQuartzClock` configured by `FQuartzClockSettings`.
    pub fn with_settings(name: &str, settings: &FQuartzClockSettings, sample_rate: f32) -> Self {
        let sr = sample_rate.max(1.0);
        let metronome = FQuartzMetronome::new(
            name,
            settings.time_signature,
            settings.pulse_overrides.clone(),
            sr as f64,
        );
        let tick_rate = *metronome.get_tick_rate();
        let clock = Self::build_inner(name, tick_rate, settings, sr, metronome, (false, false));
        clock.update_cached_state();
        clock
    }

    /// Assemble common clock fields without duplicating struct initialization.
    fn build_inner(
        name: &str,
        tick_rate: FQuartzClockTickRate,
        settings: &FQuartzClockSettings,
        sample_rate: f32,
        metronome: FQuartzMetronome,
        flags: (bool, bool),
    ) -> Self {
        Self {
            name: name.to_string(),
            tick_rate,
            time_signature: settings.time_signature,
            sample_rate,
            b_is_running: flags.0,
            b_is_paused: false,
            b_shutdown: false,
            run_time_seconds: 0.0,
            beat_count: 0.0,
            timestamp: FQuartzTransportTimeStamp::default(),
            pending_event_count: 0,
            tick_delay_frames: 0,
            metronome,
            pre_tick_commands: Arc::new(Mutex::new(VecDeque::new())),
            clock_altering_pending_commands: Vec::new(),
            pending_commands: Vec::new(),
            cached_state: Arc::new(Mutex::new(FQuartzClockState::default())),
            thread_latency_ms: 40.0,
            b_ignores_flush: settings.b_ignore_level_change,
            b_legacy_transport: flags.1,
            pending_external_effects: Vec::new(),
        }
    }

    /// Create a proxy handle observing this clock's cached state and pre-tick queue.
    pub fn create_proxy(&self) -> FQuartzClockProxy {
        FQuartzClockProxy::from_clock(self)
    }

    /// Change the tick rate at `num_frames_left` and rescale queued command deadlines.
    pub fn change_tick_rate(
        &mut self,
        mut new_tick_rate: FQuartzClockTickRate,
        num_frames_left: i32,
    ) {
        if self.b_legacy_transport {
            self.tick_rate = new_tick_rate;
            self.tick_rate.samples_per_tick =
                self.tick_rate.samples_per_tick.max(0.0) + num_frames_left.max(0) as f64;
            return;
        }
        let sr = self.sample_rate.max(1.0) as f64;
        let old_frames = self
            .metronome
            .get_tick_rate()
            .get_frames_per_tick()
            .max(1.0);
        new_tick_rate.set_sample_rate_scaled(sr, sr);
        self.metronome.set_tick_rate(new_tick_rate, num_frames_left);
        self.tick_rate = *self.metronome.get_tick_rate();
        let ratio = new_tick_rate.get_frames_per_tick() / old_frames;
        let offset = num_frames_left as f64;
        for item in self
            .pending_commands
            .iter_mut()
            .chain(self.clock_altering_pending_commands.iter_mut())
        {
            let adjusted = offset + ratio * (item.num_frames_until_exec as f64 - offset);
            item.num_frames_until_exec = adjusted.round() as i32;
        }
        self.update_cached_state();
    }

    /// Change the time signature while keeping default uniform beat subdivisions.
    pub fn change_time_signature(&mut self, new_time_signature: FQuartzTimeSignature) {
        self.change_time_signature_with_overrides(new_time_signature, Vec::new());
    }

    /// Change the time signature and odd-meter pulse overrides.
    pub fn change_time_signature_with_overrides(
        &mut self,
        new_time_signature: FQuartzTimeSignature,
        pulse_overrides: Vec<FQuartzPulseOverrideStep>,
    ) {
        self.time_signature = new_time_signature;
        self.metronome
            .set_time_signature(new_time_signature, pulse_overrides);
        if self.b_legacy_transport {
            self.update_timestamp();
        }
        self.update_cached_state();
    }

    /// Resume transport and mark all queued commands started.
    pub fn resume(&mut self) {
        self.b_is_running = true;
        self.b_is_paused = false;
        self.update_cached_state();
    }

    /// Pause transport without discarding musical position.
    pub fn pause(&mut self) {
        self.b_is_running = false;
        self.b_is_paused = true;
        self.update_cached_state();
    }

    /// Restart transport counters and optionally leave the clock paused.
    pub fn restart(&mut self, pause_after: bool) {
        self.run_time_seconds = 0.0;
        self.beat_count = 0.0;
        self.timestamp = FQuartzTransportTimeStamp::default();
        self.metronome.reset_transport();
        self.tick_delay_frames = 0;
        self.b_is_running = !pause_after;
        self.b_is_paused = pause_after;
        self.update_cached_state();
    }

    /// Stop the clock, reset metronome transport, and optionally cancel pending commands.
    pub fn stop(&mut self, cancel_pending_events: bool) {
        self.b_is_running = false;
        self.b_is_paused = true;
        self.metronome.reset_transport();
        self.tick_delay_frames = 0;
        if cancel_pending_events {
            self.cancel_all_pending();
        }
        self.sync_pending_count();
        self.update_cached_state();
    }

    /// Cancel all queued normal and clock-altering commands and collect their effects.
    fn cancel_all_pending(&mut self) {
        for item in self
            .pending_commands
            .drain(..)
            .chain(self.clock_altering_pending_commands.drain(..))
        {
            let mut cmd = item.command.lock().unwrap_or_else(|p| p.into_inner());
            let mut effects = cmd.cancel();
            self.pending_external_effects.append(&mut effects);
        }
    }

    /// Update the clock sample rate and refresh cached proxy state.
    pub fn set_sample_rate(&mut self, new_sample_rate: f32) {
        if (self.sample_rate - new_sample_rate).abs() < 1.0e-5 {
            return;
        }
        self.sample_rate = new_sample_rate.max(1.0);
        self.metronome.set_sample_rate(self.sample_rate as f64);
        self.tick_rate = *self.metronome.get_tick_rate();
        self.update_cached_state();
    }

    /// Reset metronome transport after optionally ticking `num_frames` first.
    pub fn reset_transport(&mut self, num_frames_to_tick_before_reset: i32) {
        if !self.b_legacy_transport && num_frames_to_tick_before_reset != 0 {
            self.metronome.tick(num_frames_to_tick_before_reset, 0);
        }
        self.metronome.reset_transport();
        if self.b_legacy_transport {
            self.tick_delay_frames = num_frames_to_tick_before_reset.max(0);
        }
        self.timestamp = FQuartzTransportTimeStamp::default();
        self.run_time_seconds = 0.0;
        self.beat_count = 0.0;
        self.update_cached_state();
    }

    /// Add delay frames before the metronome starts counting after `StartOtherClock`.
    pub fn add_to_tick_delay(&mut self, num_frames_of_delay_to_add: i32) {
        self.tick_delay_frames = self
            .tick_delay_frames
            .saturating_add(num_frames_of_delay_to_add.max(0));
    }

    /// Replace the tick delay frame count.
    pub fn set_tick_delay(&mut self, num_frames_of_delay: i32) {
        self.tick_delay_frames = num_frames_of_delay.max(0);
    }

    /// Shut down the clock and cancel any outstanding quantized commands.
    pub fn shutdown(&mut self) {
        self.b_shutdown = true;
        self.b_is_running = false;
        self.cancel_all_pending();
        self.sync_pending_count();
        self.update_cached_state();
    }

    /// Return the active tick rate.
    pub fn get_tick_rate(&self) -> FQuartzClockTickRate {
        self.tick_rate
    }

    /// Return the clock name.
    pub fn get_name(&self) -> &str {
        &self.name
    }

    /// Return whether level flush leaves this clock active.
    pub fn ignores_flush(&self) -> bool {
        self.b_ignores_flush
    }

    /// Return whether the clock's time signature and pulse overrides match `settings`.
    pub fn does_match_settings(&self, settings: &FQuartzClockSettings) -> bool {
        *self.metronome.get_time_signature() == settings.time_signature
            && self.metronome.get_pulse_overrides() == settings.pulse_overrides.as_slice()
    }

    /// Return whether any quantized commands are queued.
    pub fn has_pending_events(&self) -> bool {
        self.num_pending_events() > 0
    }

    /// Return the total count of queued clock-altering and normal commands.
    pub fn num_pending_events(&self) -> i32 {
        (self.pending_commands.len() + self.clock_altering_pending_commands.len()) as i32
    }

    /// Return whether transport is running and not shut down.
    pub fn is_running(&self) -> bool {
        self.b_is_running && !self.b_is_paused && !self.b_shutdown
    }

    /// Return duration in seconds for `multiplier` multiples of `quantization`.
    pub fn get_duration_of_quantization_type_in_seconds(
        &self,
        quantization: EQuartzCommandQuantization,
        multiplier: f32,
    ) -> f32 {
        compute_quantization_duration_seconds(
            self.metronome.get_tick_rate(),
            self.sample_rate as f64,
            quantization,
            multiplier,
        )
    }

    /// Return beat progress percent `[0, 1)` for `quantization`.
    pub fn get_beat_progress_percent(&self, quantization: EQuartzCommandQuantization) -> f32 {
        let Some(slot) = quantization.as_index() else {
            return 0.0;
        };
        let state = self.cached_state.lock().unwrap_or_else(|p| p.into_inner());
        state.musical_duration_phases[slot]
    }

    /// Return the current transport timestamp.
    pub fn get_current_timestamp(&self) -> FQuartzTransportTimeStamp {
        self.timestamp
    }

    /// Return elapsed transport run time in seconds.
    pub fn get_estimated_run_time(&self) -> f32 {
        self.run_time_seconds as f32
    }

    /// Subscribe a metronome queue to a single time division.
    pub fn subscribe_to_time_division(
        &mut self,
        queue: MetronomeCommandQueuePtr,
        quantization: EQuartzCommandQuantization,
    ) {
        self.metronome
            .subscribe_to_time_division(queue, quantization);
    }

    /// Subscribe a metronome queue to every time division.
    pub fn subscribe_to_all_time_divisions(&mut self, queue: MetronomeCommandQueuePtr) {
        self.metronome.subscribe_to_all_time_divisions(queue);
    }

    /// Unsubscribe a metronome queue from a single time division.
    pub fn unsubscribe_from_time_division(
        &mut self,
        queue: &MetronomeCommandQueuePtr,
        quantization: EQuartzCommandQuantization,
    ) {
        self.metronome
            .unsubscribe_from_time_division(queue, quantization);
    }

    /// Unsubscribe a metronome queue from every time division.
    pub fn unsubscribe_from_all_time_divisions(&mut self, queue: &MetronomeCommandQueuePtr) {
        self.metronome.unsubscribe_from_all_time_divisions(queue);
    }

    /// Subscribe a `FQuartzGameThreadSubscriber` to one time division.
    pub fn subscribe_subscriber_to_time_division(
        &mut self,
        subscriber: &FQuartzGameThreadSubscriber,
        quantization: EQuartzCommandQuantization,
    ) {
        self.subscribe_to_time_division(subscriber.metronome_sink(), quantization);
    }

    /// Subscribe a `FQuartzGameThreadSubscriber` to all time divisions.
    pub fn subscribe_subscriber_to_all(&mut self, subscriber: &FQuartzGameThreadSubscriber) {
        self.subscribe_to_all_time_divisions(subscriber.metronome_sink());
    }

    /// Schedule a pre-built quantized command at `boundary` and return any immediate effects.
    pub fn add_quantized_command(
        &mut self,
        boundary: FQuartzQuantizationBoundary,
        command_arc: Arc<Mutex<FQuartzQuantizedCommand>>,
    ) -> Vec<FQuartzCommandEffect> {
        let mut effects = Vec::new();
        if !self.is_running() && boundary.b_cancel_command_if_clock_is_not_running {
            let mut cmd = command_arc.lock().unwrap_or_else(|p| p.into_inner());
            return cmd.cancel();
        }
        if boundary.b_reset_clock_on_queued {
            let was_running = self.is_running();
            self.stop(true);
            self.restart(!was_running);
        }
        if !self.is_running() && boundary.b_resume_clock_on_queued {
            self.resume();
        }
        if boundary.quantization == EQuartzCommandQuantization::None {
            let mut cmd = command_arc.lock().unwrap_or_else(|p| p.into_inner());
            cmd.about_to_start();
            effects.append(&mut cmd.on_final_callback(0));
            drop(cmd);
            self.apply_local_effects(&mut effects);
            return effects;
        }
        let raw_frames = self.metronome.get_frames_until_boundary(boundary).round() as i32;
        let frames_until_exec = {
            let mut cmd = command_arc.lock().unwrap_or_else(|p| p.into_inner());
            let overridden = cmd.override_frames_until_exec(raw_frames).max(0);
            cmd.on_scheduled(self.metronome.get_tick_rate(), self.sample_rate as f64);
            cmd.update(overridden);
            if overridden == 0 {
                cmd.about_to_start();
            }
            overridden
        };
        let is_altering = command_arc
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .is_clock_altering();
        let entry = PendingCommand {
            command: command_arc,
            num_frames_until_exec: frames_until_exec,
        };
        if is_altering {
            self.clock_altering_pending_commands.push(entry);
        } else {
            self.pending_commands.push(entry);
        }
        self.sync_pending_count();
        effects
    }

    /// Initialize and queue a `FQuartzQuantizedCommandInitInfo` on this clock.
    pub fn add_quantized_init_info(
        &mut self,
        init_info: &FQuartzQuantizedCommandInitInfo,
        has_audio_device: bool,
    ) -> (f64, Vec<FQuartzCommandEffect>) {
        let Some(cmd_arc) = &init_info.quantized_command else {
            return (0.0, Vec::new());
        };
        let requires_device = cmd_arc
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .requires_audio_device();
        if !has_audio_device && requires_device {
            let effects = cmd_arc.lock().unwrap_or_else(|p| p.into_inner()).cancel();
            return (0.0, effects);
        }
        let (latency_ms, mut effects) = {
            let mut cmd = cmd_arc.lock().unwrap_or_else(|p| p.into_inner());
            cmd.on_queued(init_info, self.metronome.get_tick_rate())
        };
        let mut scheduled = self
            .add_quantized_command(init_info.quantization_boundary.clone(), Arc::clone(cmd_arc));
        effects.append(&mut scheduled);
        (latency_ms, effects)
    }

    /// Queue a game-thread `FQuartzQuantizedRequestData` onto this clock.
    pub fn add_quantized_request(
        &mut self,
        request: FQuartzQuantizedRequestData,
        has_audio_device: bool,
    ) -> (f64, Vec<FQuartzCommandEffect>) {
        let init_info =
            FQuartzQuantizedCommandInitInfo::from_request(request, self.sample_rate, None);
        self.add_quantized_init_info(&init_info, has_audio_device)
    }

    /// Queue a request inside a pre-tick closure and retain external side effects for the manager.
    pub fn add_quantized_request_deferred(
        &mut self,
        request: FQuartzQuantizedRequestData,
        has_audio_device: bool,
    ) {
        let (_, mut effects) = self.add_quantized_request(request, has_audio_device);
        self.pending_external_effects.append(&mut effects);
    }

    /// Cancel a pending command matching `target` pointer identity and return side effects.
    pub fn cancel_quantized_command(
        &mut self,
        target: &Arc<Mutex<FQuartzQuantizedCommand>>,
    ) -> (bool, Vec<FQuartzCommandEffect>) {
        let is_altering = target
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .is_clock_altering();
        let list = if is_altering {
            &mut self.clock_altering_pending_commands
        } else {
            &mut self.pending_commands
        };
        let Some(pos) = list.iter().position(|p| Arc::ptr_eq(&p.command, target)) else {
            return (false, Vec::new());
        };
        let item = list.swap_remove(pos);
        let effects = item
            .command
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .cancel();
        self.sync_pending_count();
        (true, effects)
    }

    /// Execute any pre-tick closures enqueued by `FQuartzClockProxy`.
    pub fn pump_pre_tick_commands(&mut self) {
        let queue = Arc::clone(&self.pre_tick_commands);
        let drained: Vec<FClockCommandFn> = {
            let mut guard = queue.lock().unwrap_or_else(|p| p.into_inner());
            guard.drain(..).collect()
        };
        for cmd in drained {
            cmd(self);
        }
    }

    /// Advance the clock by one sample-accurate tick span in frames.
    pub fn tick(&mut self, num_frames_until_next_tick: i32) {
        let _ = self.tick_with_effects(num_frames_until_next_tick);
    }

    /// Advance the clock by `num_frames` and return external effects needing manager/source handling.
    pub fn tick_with_effects(&mut self, num_frames: i32) -> Vec<FQuartzCommandEffect> {
        self.pump_pre_tick_commands();
        let mut effects = Vec::new();
        effects.append(&mut self.pending_external_effects);
        if !self.is_running() || self.sample_rate <= 0.0 {
            return effects;
        }
        let frames_in = num_frames.max(0);
        if self.b_legacy_transport {
            return self.tick_legacy(frames_in, effects);
        }
        if self.tick_delay_frames >= frames_in {
            self.tick_delay_frames -= frames_in;
            return effects;
        }
        let frames_of_latency =
            ((self.thread_latency_ms / 1000.0) * self.sample_rate).max(0.0) as i32;
        let orig_delay = self.tick_delay_frames;
        let mut frames_to_tick = frames_in - self.tick_delay_frames;
        let mut altering = std::mem::take(&mut self.clock_altering_pending_commands);
        Self::tick_command_list(
            &mut altering,
            frames_to_tick,
            frames_of_latency,
            orig_delay,
            &mut effects,
        );
        self.clock_altering_pending_commands = altering;
        self.apply_local_effects(&mut effects);
        let mut regular = std::mem::take(&mut self.pending_commands);
        Self::tick_command_list(
            &mut regular,
            frames_to_tick,
            frames_of_latency,
            orig_delay,
            &mut effects,
        );
        self.pending_commands = regular;
        self.apply_local_effects(&mut effects);
        frames_to_tick = (frames_in - self.tick_delay_frames).max(0);
        self.metronome.tick(frames_to_tick, frames_of_latency);
        self.tick_delay_frames = 0;
        self.timestamp = self.metronome.get_time_stamp();
        self.run_time_seconds = self.metronome.get_time_since_start();
        self.sync_pending_count();
        self.update_cached_state();
        effects
    }

    /// Advance the legacy clock mode used by existing unit tests while still pumping commands.
    fn tick_legacy(
        &mut self,
        mut frames: i32,
        mut effects: Vec<FQuartzCommandEffect>,
    ) -> Vec<FQuartzCommandEffect> {
        if self.tick_delay_frames > 0 {
            let consumed = frames.min(self.tick_delay_frames);
            self.tick_delay_frames -= consumed;
            frames -= consumed;
        }
        if frames > 0 {
            let delta_seconds = frames as f64 / self.sample_rate as f64;
            self.advance_time(delta_seconds);
        }
        self.sync_pending_count();
        self.update_cached_state();
        effects.append(&mut self.pending_external_effects);
        effects
    }

    /// Advance the clock using a wall-clock delta without an audio device.
    pub fn low_resolution_tick(&mut self, delta_time_seconds: f32) -> Vec<FQuartzCommandEffect> {
        self.pump_pre_tick_commands();
        if !self.is_running() || self.b_shutdown {
            return std::mem::take(&mut self.pending_external_effects);
        }
        if self.b_legacy_transport {
            self.advance_time(delta_time_seconds.max(0.0) as f64);
            self.update_cached_state();
            return std::mem::take(&mut self.pending_external_effects);
        }
        let frames = (delta_time_seconds.max(0.0) * self.sample_rate) as i32;
        self.tick_with_effects(frames)
    }

    /// Process one command queue list for `frames_to_tick` and apply boundary callbacks.
    fn tick_command_list(
        list: &mut Vec<PendingCommand>,
        frames_to_tick: i32,
        frames_of_latency: i32,
        frames_of_delay: i32,
        out_effects: &mut Vec<FQuartzCommandEffect>,
    ) {
        let mut idx = 0;
        while idx < list.len() {
            let entry = &mut list[idx];
            if entry.num_frames_until_exec < frames_of_latency {
                entry
                    .command
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .about_to_start();
            }
            if entry.num_frames_until_exec < frames_to_tick {
                let offset = entry.num_frames_until_exec + frames_of_delay;
                let mut produced = entry
                    .command
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .on_final_callback(offset);
                out_effects.append(&mut produced);
                list.swap_remove(idx);
            } else {
                entry.num_frames_until_exec -= frames_to_tick;
                entry
                    .command
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .update(entry.num_frames_until_exec);
                idx += 1;
            }
        }
    }

    /// Apply clock-local effects (`ChangeTickRate`, `ResetTransport`) and leave external ones.
    fn apply_local_effects(&mut self, effects: &mut Vec<FQuartzCommandEffect>) {
        let mut remaining = Vec::with_capacity(effects.len());
        for eff in effects.drain(..) {
            match eff {
                FQuartzCommandEffect::ChangeTickRate {
                    tick_rate,
                    num_frames_left,
                } => self.change_tick_rate(tick_rate, num_frames_left),
                FQuartzCommandEffect::ResetTransport { delay_frames } => {
                    self.reset_transport(0);
                    self.add_to_tick_delay(delay_frames);
                }
                other => remaining.push(other),
            }
        }
        *effects = remaining;
    }

    /// Drain effects queued via `pre_tick_commands` directly onto a mutable command consumer.
    pub fn drain_external_effects(&mut self) -> Vec<FQuartzCommandEffect> {
        std::mem::take(&mut self.pending_external_effects)
    }

    /// Push effects produced by an asynchronously queued pre-tick closure.
    pub fn record_effects(&mut self, mut effects: Vec<FQuartzCommandEffect>) {
        self.pending_external_effects.append(&mut effects);
    }

    /// Advance legacy transport time, beat count, and timestamp.
    fn advance_time(&mut self, delta_seconds: f64) {
        self.run_time_seconds += delta_seconds;
        self.beat_count = self.run_time_seconds * self.tick_rate.tick_rate as f64;
        self.update_timestamp();
    }

    /// Recompute legacy 0-based bars, beat, and fractional beat.
    fn update_timestamp(&mut self) {
        let beats_per_bar = self.time_signature.num_beats.max(1) as f64;
        self.timestamp.seconds = self.run_time_seconds;
        let bars = (self.beat_count / beats_per_bar).floor();
        let beat = (self.beat_count - bars * beats_per_bar).floor();
        let fraction = self.beat_count - bars * beats_per_bar - beat;
        self.timestamp.bars = bars as i32;
        self.timestamp.beat = beat as i32;
        self.timestamp.beat_fraction = fraction as f32;
    }

    /// Synchronize legacy `pending_event_count` counter.
    fn sync_pending_count(&mut self) {
        self.pending_event_count =
            self.pending_commands.len() + self.clock_altering_pending_commands.len();
    }

    /// Refresh the shared `FQuartzClockState` snapshot consumed by `FQuartzClockProxy`.
    fn update_cached_state(&self) {
        let mut guard = self.cached_state.lock().unwrap_or_else(|p| p.into_inner());
        guard.tick_rate = *self.metronome.get_tick_rate();
        guard.sample_rate = self.metronome.get_sample_rate();
        guard.time_stamp = self.timestamp;
        guard.run_time_in_seconds = self.run_time_seconds as f32;
        guard.is_running = self.is_running();
        let now = Instant::now();
        guard.last_tick_delta_secs = guard
            .last_tick_instant
            .map(|prev| now.saturating_duration_since(prev).as_secs_f64())
            .unwrap_or(0.0);
        guard.last_tick_instant = Some(now);
        let prev_phases = guard.musical_duration_phases;
        self.metronome
            .calculate_duration_phases(&mut guard.musical_duration_phases);
        let curr_phases = guard.musical_duration_phases;
        for (slot, delta) in guard.musical_duration_phase_deltas.iter_mut().enumerate() {
            let diff = curr_phases[slot] - prev_phases[slot];
            *delta = diff.rem_euclid(1.0);
        }
    }
}

/// Compute duration in seconds for `multiplier` units of `quantization`.
fn compute_quantization_duration_seconds(
    tick_rate: &FQuartzClockTickRate,
    sample_rate: f64,
    quantization: EQuartzCommandQuantization,
    multiplier: f32,
) -> f32 {
    if quantization == EQuartzCommandQuantization::None {
        return 0.0;
    }
    let frames = tick_rate.get_frames_per_duration(quantization);
    if sample_rate > 1.0e-6 {
        ((frames * multiplier as f64) / sample_rate) as f32
    } else {
        -1.0
    }
}
