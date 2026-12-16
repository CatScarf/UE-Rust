use crate::FSourceId;
use crate::audio_mixer_clock::FQuartzClockProxy;
use crate::audio_mixer_clock_manager::{FPersistentQuartzSubsystemData, FQuartzClockManager};
use crate::mixer_device::FMixerDevice;
use crate::quartz_clock_handle_errors::should_raise_clock_handle_script_errors;
use crate::quartz_metronome::{
    EQuartzCommandQuantization, FQuartzClockSettings, FQuartzClockTickRate,
    FQuartzQuantizationBoundary, FQuartzTransportTimeStamp,
};
use crate::quartz_quantized_commands::FQuartzQuantizedRequestData;
use crate::quartz_quantized_commands::{
    EQuartzPlaybackResolveResult, FQuartzCommandEffect, FQuartzCommandKind,
    FQuartzQuantizedCommandHandle, FQuartzQuantizedCommandInitInfo,
};
use crate::{FPlaybackParameters, audio_mixer_clock_handle};
use audio_mixer_clock_handle::{
    FCommandCallback, FQuartzTickableObjectsManager, UQuartzClockHandle,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use ue_engine::sound_wave::USoundWave;

static SIMULATE_NO_AUDIO_DEVICE: AtomicBool = AtomicBool::new(false);

/// Configure whether `UQuartzSubsystem` simulates running without an audio device (`au.Quartz.SimulateNoAudioDevice`).
pub fn set_simulate_no_audio_device(simulate: bool) {
    SIMULATE_NO_AUDIO_DEVICE.store(simulate, Ordering::SeqCst);
}

/// Return whether headless clock simulation mode is enabled.
pub fn simulate_no_audio_device() -> bool {
    SIMULATE_NO_AUDIO_DEVICE.load(Ordering::SeqCst)
}

/// World-context descriptor passed to `UQuartzSubsystem` and quantized playback helpers.
pub enum FQuartzWorldContext<'a> {
    InWorld {
        device: Option<&'a mut FMixerDevice>,
    },
    Worldless {
        object_name: &'a str,
    },
}

impl<'a> FQuartzWorldContext<'a> {
    /// Construct a valid world context backed by a live `FMixerDevice`.
    pub fn with_device(device: &'a mut FMixerDevice) -> Self {
        Self::InWorld {
            device: Some(device),
        }
    }

    /// Construct a valid world context running without an active mixer device.
    pub fn headless_world() -> Self {
        Self::InWorld { device: None }
    }

    /// Construct a non-world `UObject` context matching UE's `GetTransientPackage()` test case.
    pub fn worldless(object_name: &'a str) -> Self {
        Self::Worldless { object_name }
    }

    /// Access the live audio mixer device when present and not masked by simulation mode.
    fn mixer_device(&mut self) -> Option<&mut FMixerDevice> {
        if simulate_no_audio_device() {
            return None;
        }
        match self {
            Self::InWorld { device } => device.as_deref_mut(),
            Self::Worldless { .. } => None,
        }
    }
}

/// Validate that a `WorldContextObject` was supplied, raising a script error otherwise.
fn check_world_context(ctx: Option<&mut FQuartzWorldContext<'_>>, caller: &str) -> bool {
    if ctx.is_none() {
        audio_mixer_clock_handle::record_script_error(format!(
            "{caller}: WorldContextObject must not be None"
        ));
        return false;
    }
    true
}

/// Validate `WorldContextObject` is non-None and belongs to a world.
fn ensure_world_context<'a, 'b>(
    mut ctx: Option<&'a mut FQuartzWorldContext<'b>>,
    caller: &str,
) -> Option<&'a mut FQuartzWorldContext<'b>> {
    if !check_world_context(ctx.as_deref_mut(), caller) {
        return None;
    }
    let inner = ctx?;
    if let FQuartzWorldContext::Worldless { object_name } = inner {
        audio_mixer_clock_handle::record_script_error(format!(
            "{caller}: '{object_name}' isn't in a world"
        ));
        return None;
    }
    Some(inner)
}

/// Record a `PlayQuantized` warning and optional script error matching UE 6 behavior.
fn raise_play_quantized_error(detail: &str, check_cvar: bool) {
    let msg = format!("PlayQuantized: {detail}");
    if !check_cvar || should_raise_clock_handle_script_errors() {
        audio_mixer_clock_handle::record_script_error(msg);
    }
}

/// World-level Quartz manager creating clocks, clock handles, and driving headless/UI ticks.
pub struct UQuartzSubsystem {
    tickable_object_manager: FQuartzTickableObjectsManager,
    clock_manager_data: Arc<Mutex<FPersistentQuartzSubsystemData>>,
    b_tick_even_when_paused: bool,
}

impl Default for UQuartzSubsystem {
    /// Initialize a standalone subsystem with fresh persistent clock data.
    fn default() -> Self {
        Self::new()
    }
}

impl UQuartzSubsystem {
    /// Construct a `UQuartzSubsystem` ready for initialization with or without an audio device.
    pub fn new() -> Self {
        Self {
            tickable_object_manager: FQuartzTickableObjectsManager::default(),
            clock_manager_data: Arc::new(Mutex::new(FPersistentQuartzSubsystemData::default())),
            b_tick_even_when_paused: false,
        }
    }

    /// Connect persistent subsystem data to the active `FMixerDevice` if available.
    pub fn initialize(&mut self, world_ctx: Option<&mut FQuartzWorldContext<'_>>) {
        if let Some(FQuartzWorldContext::InWorld { device: Some(dev) }) = world_ctx {
            self.clock_manager_data = Arc::clone(&dev.quartz_subsystem_data);
            return;
        }
        self.clock_manager_data = Arc::new(Mutex::new(FPersistentQuartzSubsystemData::default()));
    }

    /// Persist subsystem clock state back onto `FMixerDevice` during world teardown.
    pub fn deinitialize(&mut self, world_ctx: Option<&mut FQuartzWorldContext<'_>>) {
        if let Some(ctx) = world_ctx
            && let Some(dev) = ctx.mixer_device()
        {
            dev.quartz_subsystem_data = Arc::clone(&self.clock_manager_data);
        }
    }

    /// Flush non-persistent clocks owned by the subsystem manager before destruction.
    pub fn begin_destroy(&mut self) {
        self.clock_manager_data
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .subsystem_clock_manager
            .flush();
    }

    /// Return whether Quartz is enabled for world simulation.
    pub fn is_quartz_enabled(&self) -> bool {
        true
    }

    /// Return whether the subsystem should keep ticking when the game world is paused.
    pub fn is_tickable_when_paused(&self) -> bool {
        self.b_tick_even_when_paused
    }

    /// Set whether the subsystem continues ticking while paused.
    pub fn set_quartz_subsystem_tickable_when_paused(&mut self, b_in_tickable: bool) {
        self.b_tick_even_when_paused = b_in_tickable;
    }

    /// Return whether any subsystem clocks or handle subscribers require game-thread ticking.
    pub fn is_tickable(&self) -> bool {
        let num_clocks = self
            .clock_manager_data
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .subsystem_clock_manager
            .get_num_clocks();
        num_clocks > 0 || self.tickable_object_manager.is_tickable()
    }

    /// Prune stale proxies, run low-resolution headless clock ticks, and pump subscribed handles.
    pub fn tick(&mut self, delta_time: f32) {
        self.prune_stale_proxies();
        self.clock_manager_data
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .subsystem_clock_manager
            .low_resolution_update(delta_time);
        self.tickable_object_manager.tick(delta_time);
    }

    /// Subscribe a `UQuartzClockHandle` to receive per-tick event notifications.
    pub fn subscribe_to_quartz_tick(&mut self, handle: &Arc<Mutex<UQuartzClockHandle>>) {
        self.tickable_object_manager
            .subscribe_to_quartz_tick(handle);
    }

    /// Unsubscribe a `UQuartzClockHandle` from per-tick event notifications.
    pub fn unsubscribe_from_quartz_tick(&mut self, handle: &Arc<Mutex<UQuartzClockHandle>>) {
        self.tickable_object_manager
            .unsubscribe_from_quartz_tick(handle);
    }

    /// Borrow a copy of a clock proxy by exact clock name if active.
    pub fn get_proxy_for_clock(&self, clock_name: &str) -> FQuartzClockProxy {
        self.find_proxy_by_name(clock_name).unwrap_or_default()
    }

    /// Register a clock proxy ticked externally outside Quartz clock managers.
    pub fn add_proxy_for_external_clock(&mut self, proxy: FQuartzClockProxy) {
        if self.find_proxy_by_name(proxy.get_clock_name()).is_some() {
            return;
        }
        self.clock_manager_data
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .active_external_clock_proxies
            .push(proxy);
    }

    /// Create or retrieve a Quartz clock and return a subscribed handle to it.
    pub fn create_new_clock(
        &mut self,
        world_ctx: Option<&mut FQuartzWorldContext<'_>>,
        clock_name: &str,
        mut settings: FQuartzClockSettings,
        b_override_settings_if_exists: bool,
        b_use_audio_engine_clock_manager: bool,
    ) -> Option<Arc<Mutex<UQuartzClockHandle>>> {
        let ctx = ensure_world_context(world_ctx, "UQuartzSubsystem::CreateNewClock")?;
        if clock_name.is_empty() {
            return None;
        }
        if settings.time_signature.num_beats < 1 {
            settings.time_signature.num_beats = 1;
        }
        let dev = ctx.mixer_device();
        let (using_audio_dev, proxy) = match dev {
            Some(device) if b_use_audio_engine_clock_manager => (
                true,
                device.quantized_event_clock_manager.get_or_create_clock(
                    clock_name,
                    &settings,
                    b_override_settings_if_exists,
                ),
            ),
            _ => {
                let data = self
                    .clock_manager_data
                    .lock()
                    .unwrap_or_else(|p| p.into_inner());
                (
                    false,
                    data.subsystem_clock_manager.get_or_create_clock(
                        clock_name,
                        &settings,
                        b_override_settings_if_exists,
                    ),
                )
            }
        };
        self.clock_manager_data
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .active_audio_mixer_clock_proxies
            .push(proxy.clone());
        let mut handle = UQuartzClockHandle::new();
        handle.init(using_audio_dev);
        handle.subscribe_to_clock(clock_name, Some(&proxy), using_audio_dev);
        let arc = Arc::new(Mutex::new(handle));
        self.tickable_object_manager.subscribe_to_quartz_tick(&arc);
        Some(arc)
    }

    /// Delete an existing Quartz clock by name (deferred on device manager, sync on subsystem).
    pub fn delete_clock_by_name(
        &mut self,
        mut world_ctx: Option<&mut FQuartzWorldContext<'_>>,
        clock_name: &str,
    ) {
        if !check_world_context(
            world_ctx.as_deref_mut(),
            "UQuartzSubsystem::DeleteClockByName",
        ) {
            return;
        }
        let mut deleted_on_device = false;
        if let Some(ctx) = world_ctx
            && let Some(device) = ctx.mixer_device()
            && device
                .quantized_event_clock_manager
                .does_clock_exist(clock_name)
        {
            device
                .quantized_event_clock_manager
                .remove_clock(clock_name, false);
            deleted_on_device = true;
        }
        if !deleted_on_device {
            let data = self
                .clock_manager_data
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            data.subsystem_clock_manager.remove_clock(clock_name, true);
        }
        self.prune_stale_proxies();
    }

    /// Delete the clock targeted by `handle`.
    pub fn delete_clock_by_handle(
        &mut self,
        mut world_ctx: Option<&mut FQuartzWorldContext<'_>>,
        handle: Option<&Arc<Mutex<UQuartzClockHandle>>>,
    ) {
        if !check_world_context(
            world_ctx.as_deref_mut(),
            "UQuartzSubsystem::DeleteClockByHandle",
        ) {
            return;
        }
        if let Some(h) = handle {
            let name = h
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .get_clock_name()
                .to_string();
            self.delete_clock_by_name(world_ctx, &name);
        }
    }

    /// Acquire a new subscribed handle targeting an already-created clock by name.
    pub fn get_handle_for_clock(
        &mut self,
        world_ctx: Option<&mut FQuartzWorldContext<'_>>,
        clock_name: &str,
    ) -> Option<Arc<Mutex<UQuartzClockHandle>>> {
        let ctx = ensure_world_context(world_ctx, "UQuartzSubsystem::GetHandleForClock")?;
        let dev = ctx.mixer_device();
        let (using_audio_dev, proxy) = match dev {
            Some(device) => {
                if !device
                    .quantized_event_clock_manager
                    .does_clock_exist(clock_name)
                {
                    return None;
                }
                (
                    true,
                    device.quantized_event_clock_manager.get_clock(clock_name),
                )
            }
            None => {
                let data = self
                    .clock_manager_data
                    .lock()
                    .unwrap_or_else(|p| p.into_inner());
                if !data.subsystem_clock_manager.does_clock_exist(clock_name) {
                    return None;
                }
                (false, data.subsystem_clock_manager.get_clock(clock_name))
            }
        };
        let mut handle = UQuartzClockHandle::new();
        handle.init(using_audio_dev);
        handle.subscribe_to_clock(clock_name, Some(&proxy), using_audio_dev);
        let arc = Arc::new(Mutex::new(handle));
        self.tickable_object_manager.subscribe_to_quartz_tick(&arc);
        Some(arc)
    }

    /// Return whether a clock with `clock_name` currently exists in active proxies.
    pub fn does_clock_exist(&self, clock_name: &str) -> bool {
        self.find_proxy_by_name(clock_name)
            .is_some_and(|p| p.does_clock_exist())
    }

    /// Return whether a named clock exists and is currently running.
    pub fn is_clock_running(&self, clock_name: &str) -> bool {
        self.find_proxy_by_name(clock_name)
            .is_some_and(|p| p.is_clock_running())
    }

    /// Return duration in seconds of `multiplier` multiples of `quantization`.
    pub fn get_duration_of_quantization_type_in_seconds(
        &self,
        clock_name: &str,
        quantization: EQuartzCommandQuantization,
        multiplier: f32,
    ) -> f32 {
        self.find_proxy_by_name(clock_name)
            .filter(|p| p.is_valid())
            .map(|p| p.get_duration_of_quantization_type_in_seconds(quantization, multiplier))
            .unwrap_or(0.0)
    }

    /// Return the current transport timestamp for `clock_name`.
    pub fn get_current_clock_timestamp(&self, clock_name: &str) -> FQuartzTransportTimeStamp {
        self.find_proxy_by_name(clock_name)
            .filter(|p| p.is_valid())
            .map(|p| p.get_current_clock_timestamp())
            .unwrap_or_default()
    }

    /// Return estimated run time in seconds for `clock_name`.
    pub fn get_estimated_clock_run_time(&self, clock_name: &str) -> f32 {
        self.find_proxy_by_name(clock_name)
            .filter(|p| p.is_valid())
            .map(|p| p.get_estimated_clock_run_time_seconds())
            .unwrap_or(0.0)
    }

    /// Return average game-thread to audio-render-thread latency in milliseconds.
    pub fn get_game_thread_to_audio_render_thread_average_latency(
        &self,
        world_ctx: Option<&mut FQuartzWorldContext<'_>>,
    ) -> f32 {
        self.query_gt_to_art_latency(
            world_ctx,
            "UQuartzSubsystem::GetGameThreadToAudioRenderThreadAverageLatency",
            |mgr| mgr.get_lifetime_average_latency(),
        )
    }

    /// Return minimum game-thread to audio-render-thread latency in milliseconds.
    pub fn get_game_thread_to_audio_render_thread_min_latency(
        &self,
        world_ctx: Option<&mut FQuartzWorldContext<'_>>,
    ) -> f32 {
        self.query_gt_to_art_latency(
            world_ctx,
            "UQuartzSubsystem::GetGameThreadToAudioRenderThreadMinLatency",
            |mgr| mgr.get_min_latency(),
        )
    }

    /// Return maximum game-thread to audio-render-thread latency in milliseconds.
    pub fn get_game_thread_to_audio_render_thread_max_latency(
        &self,
        world_ctx: Option<&mut FQuartzWorldContext<'_>>,
    ) -> f32 {
        self.query_gt_to_art_latency(
            world_ctx,
            "UQuartzSubsystem::GetGameThreadToAudioRenderThreadMaxLatency",
            |mgr| mgr.get_max_latency(),
        )
    }

    /// Query one GT-to-ART latency metric using the device manager when present.
    fn query_gt_to_art_latency(
        &self,
        mut world_ctx: Option<&mut FQuartzWorldContext<'_>>,
        caller: &str,
        reader: impl FnOnce(&FQuartzClockManager) -> f32,
    ) -> f32 {
        if !check_world_context(world_ctx.as_deref_mut(), caller) {
            return 0.0;
        }
        if let Some(ctx) = world_ctx
            && let Some(device) = ctx.mixer_device()
        {
            return reader(&device.quantized_event_clock_manager);
        }
        let data = self
            .clock_manager_data
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        reader(&data.subsystem_clock_manager)
    }

    /// Return average audio-render-thread to game-thread latency in milliseconds.
    pub fn get_audio_render_thread_to_game_thread_average_latency(&mut self) -> f32 {
        self.tickable_object_manager
            .latency_tracker
            .get_lifetime_average_latency()
    }

    /// Return minimum audio-render-thread to game-thread latency in milliseconds.
    pub fn get_audio_render_thread_to_game_thread_min_latency(&mut self) -> f32 {
        self.tickable_object_manager
            .latency_tracker
            .get_min_latency()
    }

    /// Return maximum audio-render-thread to game-thread latency in milliseconds.
    pub fn get_audio_render_thread_to_game_thread_max_latency(&mut self) -> f32 {
        self.tickable_object_manager
            .latency_tracker
            .get_max_latency()
    }

    /// Return estimated round-trip average latency in milliseconds.
    pub fn get_round_trip_average_latency(
        &mut self,
        mut world_ctx: Option<&mut FQuartzWorldContext<'_>>,
    ) -> f32 {
        if !check_world_context(
            world_ctx.as_deref_mut(),
            "UQuartzSubsystem::GetRoundTripAverageLatency",
        ) {
            return 0.0;
        }
        self.get_audio_render_thread_to_game_thread_average_latency()
            + self.get_game_thread_to_audio_render_thread_average_latency(world_ctx)
    }

    /// Return estimated round-trip minimum latency in milliseconds.
    pub fn get_round_trip_min_latency(
        &mut self,
        mut world_ctx: Option<&mut FQuartzWorldContext<'_>>,
    ) -> f32 {
        if !check_world_context(
            world_ctx.as_deref_mut(),
            "UQuartzSubsystem::GetRoundTripMinLatency",
        ) {
            return 0.0;
        }
        self.get_audio_render_thread_to_game_thread_min_latency()
            + self.get_game_thread_to_audio_render_thread_min_latency(world_ctx)
    }

    /// Return estimated round-trip maximum latency in milliseconds.
    pub fn get_round_trip_max_latency(
        &mut self,
        mut world_ctx: Option<&mut FQuartzWorldContext<'_>>,
    ) -> f32 {
        if !check_world_context(
            world_ctx.as_deref_mut(),
            "UQuartzSubsystem::GetRoundTripMaxLatency",
        ) {
            return 0.0;
        }
        self.get_audio_render_thread_to_game_thread_max_latency()
            + self.get_game_thread_to_audio_render_thread_max_latency(world_ctx)
    }

    /// Remove stale proxies referencing clocks that have been destroyed.
    pub fn prune_stale_proxies(&mut self) {
        let mut data = self
            .clock_manager_data
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        data.active_external_clock_proxies.retain(|p| p.is_valid());
        data.active_audio_mixer_clock_proxies
            .retain(|p| p.is_valid());
    }

    /// Look up a cached clock proxy matching `clock_name`.
    fn find_proxy_by_name(&self, clock_name: &str) -> Option<FQuartzClockProxy> {
        let data = self
            .clock_manager_data
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        if let Some(found) = data
            .active_audio_mixer_clock_proxies
            .iter()
            .find(|p| *p == clock_name)
        {
            return Some(found.clone());
        }
        data.active_external_clock_proxies
            .iter()
            .find(|p| *p == clock_name)
            .cloned()
    }

    /// Build request data for quantized sound playback matching UE's subsystem helper.
    pub fn create_request_data_for_schedule_play_sound(
        handle: &Arc<Mutex<UQuartzClockHandle>>,
        callback: Option<FCommandCallback>,
        boundary: FQuartzQuantizationBoundary,
    ) -> FQuartzQuantizedRequestData {
        let mut guard = handle.lock().unwrap_or_else(|p| p.into_inner());
        guard.build_request_data(
            FQuartzCommandKind::PlaySound {
                source_id: None,
                b_is_canceled: false,
            },
            "",
            boundary,
            callback,
        )
    }

    /// Build request data for quantized tick rate changes.
    pub fn create_request_data_for_tick_rate_change(
        handle: &Arc<Mutex<UQuartzClockHandle>>,
        callback: Option<FCommandCallback>,
        new_tick_rate: FQuartzClockTickRate,
        boundary: FQuartzQuantizationBoundary,
    ) -> FQuartzQuantizedRequestData {
        let mut guard = handle.lock().unwrap_or_else(|p| p.into_inner());
        guard.build_request_data(
            FQuartzCommandKind::TickRateChange {
                tick_rate: new_tick_rate,
            },
            "",
            boundary,
            callback,
        )
    }

    /// Resolve a clock handle into play request data matching `ResolveQuartzPlayback`.
    pub fn resolve_quartz_playback(
        handle: Option<&Arc<Mutex<UQuartzClockHandle>>>,
        callback: Option<FCommandCallback>,
        boundary: FQuartzQuantizationBoundary,
    ) -> (EQuartzPlaybackResolveResult, FQuartzQuantizedRequestData) {
        let Some(clock_handle) = handle else {
            return (
                EQuartzPlaybackResolveResult::NoHandle,
                FQuartzQuantizedRequestData::default(),
            );
        };
        let req =
            Self::create_request_data_for_schedule_play_sound(clock_handle, callback, boundary);
        let exists = clock_handle
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .does_clock_exist();
        let status = if exists {
            EQuartzPlaybackResolveResult::Valid
        } else {
            EQuartzPlaybackResolveResult::ClockMissing
        };
        (status, req)
    }

    /// Schedule sample-accurate quantized sound playback matching `UAudioMixerBlueprintLibrary::PlayQuantized`.
    pub fn play_quantized(
        world_ctx: Option<&mut FQuartzWorldContext<'_>>,
        wave: Option<Arc<USoundWave>>,
        clock_handle: Option<&Arc<Mutex<UQuartzClockHandle>>>,
        boundary: FQuartzQuantizationBoundary,
        callback: Option<FCommandCallback>,
    ) -> Result<(FSourceId, FQuartzQuantizedCommandHandle), String> {
        let Some(sound) = wave else {
            raise_play_quantized_error("Component must not be None", false);
            return Err("PlayQuantized: Component must not be None".into());
        };
        let Some(handle) = clock_handle else {
            raise_play_quantized_error("ClockHandle must not be None", false);
            return Err("PlayQuantized: ClockHandle must not be None".into());
        };
        let (status, request) = Self::resolve_quartz_playback(Some(handle), callback, boundary);
        if status == EQuartzPlaybackResolveResult::ClockMissing {
            let clock_name = handle
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .get_clock_name()
                .to_string();
            raise_play_quantized_error(&format!("the clock '{clock_name}' no longer exists"), true);
            return Err(format!(
                "PlayQuantized: the clock '{clock_name}' no longer exists"
            ));
        }
        let Some(ctx) = ensure_world_context(world_ctx, "PlayQuantized") else {
            return Err("PlayQuantized: invalid world context".into());
        };
        let Some(device) = ctx.mixer_device() else {
            return Err("PlayQuantized: no active audio mixer device".into());
        };
        let sample_rate = device.sample_rate;
        let source_id = device
            .source_manager
            .play(sound, FPlaybackParameters::default())?;
        device
            .source_manager
            .pause_sound_for_quantization_command(source_id);
        let mut init_info =
            FQuartzQuantizedCommandInitInfo::from_request(request, sample_rate, Some(source_id));
        let (cmd_handle, effects) = device
            .quantized_event_clock_manager
            .add_command_to_clock(&mut init_info);
        for eff in effects {
            match eff {
                FQuartzCommandEffect::StartSource {
                    source_id: sid,
                    sub_buffer_delay_frames,
                } => {
                    device
                        .source_manager
                        .set_sub_buffer_delay_for_sound(sid, sub_buffer_delay_frames);
                    device
                        .source_manager
                        .unpause_sound_for_quantization_command(sid);
                }
                FQuartzCommandEffect::CancelSource(sid) => {
                    device
                        .source_manager
                        .unpause_sound_for_quantization_command(sid);
                    device.source_manager.cancel_quantized_sound(sid);
                }
                _ => {}
            }
        }
        Ok((source_id, cmd_handle))
    }
}
