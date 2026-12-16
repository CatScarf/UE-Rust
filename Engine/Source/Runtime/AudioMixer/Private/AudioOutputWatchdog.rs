use crate::audio_device_notification_subsystem::EAudioDeviceChangedState;
use crossbeam_queue::SegQueue;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

const MIN_STALL_THRESHOLD_MS: i32 = 100;
const MIN_STARVE_SUSTAIN_MS: i32 = 1;
const NULL_RENDER_BACKEND_FALLBACK_MS: i32 = 5000;
const MIN_NULL_RENDER_STUCK_MS: i32 = NULL_RENDER_BACKEND_FALLBACK_MS;
const CORRUPT_REARM_CLEAN_TICKS: i32 = 5;
const DEVICE_LOST_SWAP_MATCH_WINDOW_SEC: f64 = 10.0;
const DEVICE_LOST_RECOVERY_SETTLE_SEC: f64 = 1.0;

/// Reason an audio device health event was reported matching `Audio::EAudioDeviceHealthReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum EAudioDeviceHealthReason {
    Stall = 0,
    Starved = 1,
    Corrupt = 2,
    DeviceLost = 3,
    NullRenderFallback = 4,
    Recovered = 5,
}

impl EAudioDeviceHealthReason {
    /// Return the stable analytics/CSV token matching global `LexToString(EAudioDeviceHealthReason)`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Stall => "Stall",
            Self::Starved => "Starved",
            Self::Corrupt => "Corrupt",
            Self::DeviceLost => "DeviceLost",
            Self::NullRenderFallback => "NullRenderFallback",
            Self::Recovered => "Recovered",
        }
    }

    /// Parse a case-insensitive simulated reason name matching `ParseSimulatedReason`.
    pub fn parse_simulated(input: &str) -> Option<Self> {
        if input.eq_ignore_ascii_case("Stall") {
            Some(Self::Stall)
        } else if input.eq_ignore_ascii_case("Starved") {
            Some(Self::Starved)
        } else if input.eq_ignore_ascii_case("Corrupt") {
            Some(Self::Corrupt)
        } else if input.eq_ignore_ascii_case("DeviceLost") {
            Some(Self::DeviceLost)
        } else if input.eq_ignore_ascii_case("NullRenderFallback") {
            Some(Self::NullRenderFallback)
        } else {
            None
        }
    }

    fn from_raw(raw: i32) -> Option<Self> {
        match raw {
            0 => Some(Self::Stall),
            1 => Some(Self::Starved),
            2 => Some(Self::Corrupt),
            3 => Some(Self::DeviceLost),
            4 => Some(Self::NullRenderFallback),
            5 => Some(Self::Recovered),
            _ => None,
        }
    }
}

/// Platform endpoint metadata passed to `NotifyDeviceSwap`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FAudioPlatformDeviceInfo {
    pub device_id: String,
    pub sample_rate: i32,
    pub num_channels: i32,
    pub b_is_system_default: bool,
}

/// Device-health report payload matching `Audio::FAudioDeviceHealthReport`.
#[derive(Clone, Debug, PartialEq)]
pub struct FAudioDeviceHealthReport {
    pub reason: EAudioDeviceHealthReason,
    pub duration_ms: f64,
    pub platform_api: String,
    pub device_name: String,
    pub audio_device_id: String,
    pub sample_rate: i32,
    pub num_channels: i32,
    pub active_sources: i32,
    pub last_buffer_peak: f32,
    pub session_time_sec: f64,
    pub b_is_synthetic: bool,
}

impl Default for FAudioDeviceHealthReport {
    /// Initialize a default health report matching UE 6 defaults.
    fn default() -> Self {
        Self {
            reason: EAudioDeviceHealthReason::Stall,
            duration_ms: 0.0,
            platform_api: String::new(),
            device_name: String::new(),
            audio_device_id: String::new(),
            sample_rate: 0,
            num_channels: 0,
            active_sources: 0,
            last_buffer_peak: 0.0,
            session_time_sec: 0.0,
            b_is_synthetic: false,
        }
    }
}

impl FAudioDeviceHealthReport {
    /// Return the canonical CSV header matching `FDeviceHealthCsvSink::OpenFile`.
    pub fn csv_header() -> &'static str {
        "TimestampUtc,Reason,DurationMs,PlatformApi,DeviceName,AudioDeviceId,SampleRate,NumChannels,ActiveSources,LastBufferPeak,SessionTimeSec,IsSynthetic"
    }

    /// Format this report as a single RFC-escaped CSV row matching `FDeviceHealthCsvSink::OnEvent`.
    pub fn to_csv_row(&self, timestamp_utc: &str) -> String {
        format!(
            "{},{},{:.1},{},{},{},{},{},{},{:.6},{:.3},{}",
            timestamp_utc,
            self.reason.as_str(),
            self.duration_ms,
            csv_escape(&self.platform_api),
            csv_escape(&self.device_name),
            csv_escape(&self.audio_device_id),
            self.sample_rate,
            self.num_channels,
            self.active_sources,
            self.last_buffer_peak,
            self.session_time_sec,
            i32::from(self.b_is_synthetic),
        )
    }
}

/// Telemetry CVar configuration mirroring `au.Telemetry.*`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FAudioTelemetryConfig {
    pub b_enabled: bool,
    pub stall_threshold_ms: i32,
    pub underrun_threshold: i32,
    pub starve_sustain_ms: i32,
    pub max_events_per_session: i32,
    pub null_render_stuck_ms: i32,
    pub b_csv_sink: bool,
}

impl Default for FAudioTelemetryConfig {
    /// Initialize defaults matching UE 6 `au.Telemetry.*` console variables.
    fn default() -> Self {
        Self {
            b_enabled: false,
            stall_threshold_ms: 2000,
            underrun_threshold: 2,
            starve_sustain_ms: 2000,
            max_events_per_session: 10,
            null_render_stuck_ms: NULL_RENDER_BACKEND_FALLBACK_MS + 1000,
            b_csv_sink: false,
        }
    }
}

/// Platform backend snapshot sampled once per watchdog game-thread tick.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FAudioWatchdogPlatformSnapshot {
    pub platform_api: String,
    pub underrun_count: i32,
    pub b_using_null_device: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EHealthState {
    Healthy,
    Stalled,
    Starved,
}

struct FDeferredDeviceInfo {
    device_id: String,
    sample_rate: i32,
    num_channels: i32,
    b_is_system_default: bool,
    swap_time_sec: f64,
}

#[derive(Default)]
struct FDeviceSnapshot {
    device_id: String,
    previous_device_id: String,
    device_swap_time_sec: f64,
    sample_rate: i32,
    num_channels: i32,
    b_is_system_default: bool,
}

type HealthListener = Box<dyn FnMut(&FAudioDeviceHealthReport) + Send>;

#[derive(Default)]
struct FGlobalHealthBus {
    next_id: u64,
    listeners: Vec<(u64, HealthListener)>,
    csv_enabled: bool,
    csv_path: Option<PathBuf>,
    csv_header_written: bool,
}

fn global_health_bus() -> &'static Mutex<FGlobalHealthBus> {
    static BUS: OnceLock<Mutex<FGlobalHealthBus>> = OnceLock::new();
    BUS.get_or_init(|| Mutex::new(FGlobalHealthBus::default()))
}

/// Audio output health watchdog matching `Audio::FAudioOutputWatchdog`.
pub struct FAudioOutputWatchdog {
    config: FAudioTelemetryConfig,
    device_snapshot: FDeviceSnapshot,
    deferred_device_infos: SegQueue<FDeferredDeviceInfo>,
    last_render_exit_sec_bits: AtomicU64,
    active_sources_at_last_render: AtomicI32,
    non_finite_render_events: AtomicI32,
    pending_simulated_report: AtomicI32,
    current_state: EHealthState,
    state_entered_at: f64,
    fault_onset_sec: f64,
    b_fault_onset_valid: bool,
    fault_onset_kind: EHealthState,
    events_this_session: i32,
    b_reported_current: bool,
    last_underrun_total: i32,
    b_underrun_baseline_valid: bool,
    last_non_finite_total: i32,
    b_corrupt_reported: bool,
    clean_ticks_since_corrupt: i32,
    null_device_entered_at: f64,
    b_null_render_reported: bool,
    device_lost_at: f64,
    b_device_lost_reported: bool,
    device_lost_healthy_since: f64,
    force_underrun_until_sec: f64,
    b_forced_underrun_episode_active: bool,
    injected_underrun_total: i32,
    session_start_sec: f64,
    b_app_suspended: AtomicBool,
    b_app_resume_pending: AtomicBool,
    b_context_suspended: AtomicBool,
    context_resume_count: AtomicU32,
    last_seen_context_resume_count: u32,
    platform_api: String,
    local_listeners: Vec<(u64, HealthListener)>,
    next_local_listener_id: u64,
    emitted_reports: Vec<FAudioDeviceHealthReport>,
}

impl FAudioOutputWatchdog {
    /// Construct a watchdog seeded from the initial platform device snapshot at `now_sec`.
    pub fn new(initial_info: FAudioPlatformDeviceInfo, platform_api: String, now_sec: f64) -> Self {
        Self {
            config: FAudioTelemetryConfig::default(),
            device_snapshot: FDeviceSnapshot {
                device_id: initial_info.device_id,
                previous_device_id: String::new(),
                device_swap_time_sec: 0.0,
                sample_rate: initial_info.sample_rate,
                num_channels: initial_info.num_channels,
                b_is_system_default: initial_info.b_is_system_default,
            },
            deferred_device_infos: SegQueue::new(),
            last_render_exit_sec_bits: AtomicU64::new(now_sec.to_bits()),
            active_sources_at_last_render: AtomicI32::new(0),
            non_finite_render_events: AtomicI32::new(0),
            pending_simulated_report: AtomicI32::new(-1),
            current_state: EHealthState::Healthy,
            state_entered_at: 0.0,
            fault_onset_sec: 0.0,
            b_fault_onset_valid: false,
            fault_onset_kind: EHealthState::Healthy,
            events_this_session: 0,
            b_reported_current: false,
            last_underrun_total: 0,
            b_underrun_baseline_valid: false,
            last_non_finite_total: 0,
            b_corrupt_reported: false,
            clean_ticks_since_corrupt: 0,
            null_device_entered_at: 0.0,
            b_null_render_reported: false,
            device_lost_at: 0.0,
            b_device_lost_reported: false,
            device_lost_healthy_since: 0.0,
            force_underrun_until_sec: 0.0,
            b_forced_underrun_episode_active: false,
            injected_underrun_total: 0,
            session_start_sec: now_sec,
            b_app_suspended: AtomicBool::new(false),
            b_app_resume_pending: AtomicBool::new(false),
            b_context_suspended: AtomicBool::new(false),
            context_resume_count: AtomicU32::new(0),
            last_seen_context_resume_count: 0,
            platform_api,
            local_listeners: Vec::new(),
            next_local_listener_id: 0,
            emitted_reports: Vec::new(),
        }
    }

    /// Return current telemetry configuration.
    pub fn config(&self) -> &FAudioTelemetryConfig {
        &self.config
    }

    /// Mutably access telemetry configuration.
    pub fn config_mut(&mut self) -> &mut FAudioTelemetryConfig {
        &mut self.config
    }

    /// Return all health reports emitted by this watchdog instance.
    pub fn emitted_reports(&self) -> &[FAudioDeviceHealthReport] {
        &self.emitted_reports
    }

    /// Return the current failure-report count recorded in this session (Recovered exempt).
    pub fn events_this_session(&self) -> i32 {
        self.events_this_session
    }

    /// Register a local per-instance listener invoked on each emitted health report.
    pub fn add_local_listener(
        &mut self,
        cb: impl FnMut(&FAudioDeviceHealthReport) + Send + 'static,
    ) -> u64 {
        self.next_local_listener_id += 1;
        let id = self.next_local_listener_id;
        self.local_listeners.push((id, Box::new(cb)));
        id
    }

    /// Unregister a local listener by handle.
    pub fn remove_local_listener(&mut self, handle: u64) {
        self.local_listeners.retain(|(id, _)| *id != handle);
    }

    /// Subscribe to the global `FAudioOutputWatchdog::OnHealthEvent` multicast bus.
    pub fn add_health_event_listener(
        cb: impl FnMut(&FAudioDeviceHealthReport) + Send + 'static,
    ) -> u64 {
        let mut bus = global_health_bus()
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        bus.next_id += 1;
        let id = bus.next_id;
        bus.listeners.push((id, Box::new(cb)));
        id
    }

    /// Unsubscribe from the global `FAudioOutputWatchdog::OnHealthEvent` multicast bus.
    pub fn remove_health_event_listener(handle: u64) {
        let mut bus = global_health_bus()
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        bus.listeners.retain(|(id, _)| *id != handle);
    }

    /// Configure the dev/test CSV sink file path and enabled state.
    pub fn configure_csv_sink(enabled: bool, path: Option<PathBuf>) {
        let mut bus = global_health_bus()
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        bus.csv_enabled = enabled;
        if bus.csv_path != path {
            bus.csv_path = path;
            bus.csv_header_written = false;
        }
    }

    /// Return the currently active CSV sink file path matching `GetCsvSinkFilePathForTest`.
    pub fn get_csv_sink_file_path_for_test() -> Option<PathBuf> {
        let bus = global_health_bus()
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        if bus.csv_header_written {
            bus.csv_path.clone()
        } else {
            None
        }
    }

    /// Emit a synthetic report through the shared global sink matching `DebugEmitReport`.
    pub fn debug_emit_report(reason: EAudioDeviceHealthReason, b_is_synthetic: bool) {
        let report = FAudioDeviceHealthReport {
            reason,
            b_is_synthetic,
            platform_api: "Test".to_string(),
            device_name: "(synthetic)".to_string(),
            ..FAudioDeviceHealthReport::default()
        };
        emit_global_health_report(&report);
    }

    /// Refresh heartbeat and scan for non-finite samples on audio render exit.
    pub fn on_render_exit(&self, output_buffer: &[f32], active_sources: i32, now_sec: f64) {
        if !self.config.b_enabled {
            self.last_render_exit_sec_bits
                .store(now_sec.to_bits(), Ordering::Relaxed);
            return;
        }
        if output_buffer.iter().any(|s| !s.is_finite()) {
            self.non_finite_render_events
                .fetch_add(1, Ordering::Relaxed);
        }
        self.active_sources_at_last_render
            .store(active_sources, Ordering::Relaxed);
        self.last_render_exit_sec_bits
            .store(now_sec.to_bits(), Ordering::Release);
    }

    /// Latch a device-lost edge report on the game thread at `now_sec`.
    pub fn on_device_lost(&mut self, now_sec: f64) {
        if !self.config.b_enabled || self.b_device_lost_reported {
            return;
        }
        if self.events_this_session >= self.config.max_events_per_session {
            return;
        }
        self.device_lost_at = now_sec;
        self.device_lost_healthy_since = 0.0;
        self.b_device_lost_reported = true;
        let report = self.make_report(EAudioDeviceHealthReason::DeviceLost, 0.0, now_sec);
        self.report(report);
    }

    /// Handle a native device-removed notification matching `HandleDeviceRemovedNative`.
    pub fn handle_device_removed(&mut self, device_id: &str, now_sec: f64) {
        if !self.config.b_enabled {
            return;
        }
        if self.is_our_render_device(device_id, now_sec) {
            self.on_device_lost(now_sec);
        }
    }

    /// Handle a native device-state-changed notification matching `HandleDeviceStateChangedNative`.
    pub fn handle_device_state_changed(
        &mut self,
        device_id: &str,
        new_state: EAudioDeviceChangedState,
        now_sec: f64,
    ) {
        if !self.config.b_enabled {
            return;
        }
        let unavailable = matches!(
            new_state,
            EAudioDeviceChangedState::Disabled
                | EAudioDeviceChangedState::NotPresent
                | EAudioDeviceChangedState::Unplugged
        );
        if unavailable && self.is_our_render_device(device_id, now_sec) {
            self.on_device_lost(now_sec);
        }
    }

    /// Lock-free producer notification of a completed device swap at `swap_time_sec`.
    pub fn notify_device_swap(&self, info: FAudioPlatformDeviceInfo, swap_time_sec: f64) {
        self.deferred_device_infos.push(FDeferredDeviceInfo {
            device_id: info.device_id,
            sample_rate: info.sample_rate,
            num_channels: info.num_channels,
            b_is_system_default: info.b_is_system_default,
            swap_time_sec,
        });
    }

    /// Record mixer-context suspension (`SuspendContext`).
    pub fn notify_context_suspended(&self) {
        self.b_context_suspended.store(true, Ordering::Release);
    }

    /// Record mixer-context resume, bumping the resume counter only after a real suspend.
    pub fn notify_context_resumed(&self) {
        if self.b_context_suspended.swap(false, Ordering::AcqRel) {
            self.context_resume_count.fetch_add(1, Ordering::Release);
        }
    }

    /// Record app deactivate/background suspension (`HandleAppSuspend`).
    pub fn handle_app_suspend(&self) {
        self.b_app_suspended.store(true, Ordering::Release);
    }

    /// Record app reactivate/foreground resume (`HandleAppResume`) at `now_sec`.
    pub fn handle_app_resume(&self, now_sec: f64) {
        self.last_render_exit_sec_bits
            .store(now_sec.to_bits(), Ordering::Release);
        self.b_app_resume_pending.store(true, Ordering::Release);
        self.b_app_suspended.store(false, Ordering::Release);
    }

    /// Queue a synthetic report to fire on the next game-thread tick (`au.Telemetry.Simulate`).
    pub fn trigger_simulated_report(&self, reason: EAudioDeviceHealthReason) {
        self.pending_simulated_report
            .store(reason as i32, Ordering::Release);
    }

    /// Inject underruns for `duration_sec` to exercise the organic starvation pipeline.
    pub fn trigger_forced_underruns(&mut self, duration_sec: f64, now_sec: f64) {
        self.force_underrun_until_sec = now_sec + duration_sec.max(0.0);
        self.b_forced_underrun_episode_active = true;
    }

    /// Execute one game-thread watchdog evaluation step at wall-clock time `now_sec`.
    pub fn tick_at(&mut self, now_sec: f64, platform: &FAudioWatchdogPlatformSnapshot) -> bool {
        self.update_device_snapshot();
        if !platform.platform_api.is_empty() {
            self.platform_api = platform.platform_api.clone();
        }
        if !self.config.b_enabled {
            self.pending_simulated_report.store(-1, Ordering::Relaxed);
            self.reset_transient_detection_state();
            return true;
        }

        let eff_stall_ms = self.config.stall_threshold_ms.max(MIN_STALL_THRESHOLD_MS);
        let eff_starve_ms = self.config.starve_sustain_ms.max(MIN_STARVE_SUSTAIN_MS);
        let eff_null_ms = self
            .config
            .null_render_stuck_ms
            .max(MIN_NULL_RENDER_STUCK_MS);

        let suspend_gate_exit_sec =
            f64::from_bits(self.last_render_exit_sec_bits.load(Ordering::Acquire));
        let context_suspended_and_quiet = self.b_context_suspended.load(Ordering::Acquire)
            && (now_sec - suspend_gate_exit_sec) * 1000.0 > f64::from(eff_stall_ms);
        if self.b_app_suspended.load(Ordering::Acquire) || context_suspended_and_quiet {
            self.pending_simulated_report.store(-1, Ordering::Relaxed);
            self.close_open_episodes_for_suspend(now_sec);
            self.reset_transient_detection_state();
            return true;
        }

        let cur_ctx_resume = self.context_resume_count.load(Ordering::Acquire);
        let ctx_resumed = cur_ctx_resume != self.last_seen_context_resume_count;
        self.last_seen_context_resume_count = cur_ctx_resume;
        if self.b_app_resume_pending.swap(false, Ordering::Acquire) || ctx_resumed {
            self.close_open_episodes_for_suspend(now_sec);
            self.last_render_exit_sec_bits
                .store(now_sec.to_bits(), Ordering::Release);
            self.reset_transient_detection_state();
        }

        let sim_raw = self.pending_simulated_report.swap(-1, Ordering::Acquire);
        if let Some(reason) = EAudioDeviceHealthReason::from_raw(sim_raw) {
            let mut sim = self.make_report(reason, 0.0, now_sec);
            sim.b_is_synthetic = true;
            self.dispatch_report(sim);
        }

        let last_exit_sec = f64::from_bits(self.last_render_exit_sec_bits.load(Ordering::Acquire));
        let stall_ms = (now_sec - last_exit_sec) * 1000.0;
        let b_stalled = stall_ms > f64::from(eff_stall_ms);

        let eff_underrun_thr = self.config.underrun_threshold.max(1);
        if self.force_underrun_until_sec > 0.0 && now_sec < self.force_underrun_until_sec {
            self.injected_underrun_total += eff_underrun_thr;
        }
        let underrun_total = platform.underrun_count + self.injected_underrun_total;
        let b_starving_this_tick = if self.b_underrun_baseline_valid && !b_stalled {
            (underrun_total - self.last_underrun_total) >= eff_underrun_thr
        } else {
            false
        };
        self.last_underrun_total = underrun_total;
        self.b_underrun_baseline_valid = true;

        self.update_stall_and_starvation(
            now_sec,
            last_exit_sec,
            b_stalled,
            b_starving_this_tick,
            eff_starve_ms,
        );
        self.update_null_device(now_sec, platform.b_using_null_device, eff_null_ms);
        self.update_device_lost_recovery(
            now_sec,
            last_exit_sec,
            b_stalled,
            platform.b_using_null_device,
        );
        self.update_corruption(now_sec);
        true
    }

    fn update_stall_and_starvation(
        &mut self,
        now_sec: f64,
        last_exit_sec: f64,
        b_stalled: bool,
        b_starving_this_tick: bool,
        eff_starve_ms: i32,
    ) {
        let b_raw_fault = b_stalled || b_starving_this_tick;
        let raw_kind = if b_stalled {
            EHealthState::Stalled
        } else if b_starving_this_tick {
            EHealthState::Starved
        } else {
            EHealthState::Healthy
        };
        let prev_onset = self.fault_onset_sec;
        let prev_onset_valid = self.b_fault_onset_valid;
        if b_raw_fault && (!self.b_fault_onset_valid || raw_kind != self.fault_onset_kind) {
            self.fault_onset_sec = if b_stalled { last_exit_sec } else { now_sec };
            self.fault_onset_kind = raw_kind;
            self.b_fault_onset_valid = true;
        }

        let b_starved_sustained = b_starving_this_tick
            && self.b_fault_onset_valid
            && self.fault_onset_kind == EHealthState::Starved
            && ((now_sec - self.fault_onset_sec) * 1000.0) >= f64::from(eff_starve_ms);
        let desired = if b_stalled {
            EHealthState::Stalled
        } else if b_starved_sustained {
            EHealthState::Starved
        } else {
            EHealthState::Healthy
        };

        if desired != self.current_state {
            if self.current_state != EHealthState::Healthy
                && self.b_reported_current
                && !self.b_device_lost_reported
            {
                let dur = if prev_onset_valid {
                    (now_sec - prev_onset) * 1000.0
                } else {
                    (now_sec - self.state_entered_at) * 1000.0
                };
                let rec = self.make_report(EAudioDeviceHealthReason::Recovered, dur, now_sec);
                self.report(rec);
            }
            self.current_state = desired;
            self.state_entered_at = now_sec;
            self.b_reported_current = false;
        }

        if !self.b_reported_current
            && self.current_state != EHealthState::Healthy
            && self.events_this_session < self.config.max_events_per_session
        {
            let dur = if self.b_fault_onset_valid {
                (now_sec - self.fault_onset_sec) * 1000.0
            } else {
                0.0
            };
            let reason = if self.current_state == EHealthState::Stalled {
                EAudioDeviceHealthReason::Stall
            } else {
                EAudioDeviceHealthReason::Starved
            };
            let rep = self.make_report(reason, dur, now_sec);
            self.report(rep);
            self.b_reported_current = true;
        }

        if !b_raw_fault && self.current_state == EHealthState::Healthy {
            self.b_fault_onset_valid = false;
            self.fault_onset_kind = EHealthState::Healthy;
            if self.force_underrun_until_sec <= 0.0 || now_sec >= self.force_underrun_until_sec {
                self.b_forced_underrun_episode_active = false;
            }
        }
    }

    fn update_null_device(&mut self, now_sec: f64, b_on_null_device: bool, eff_null_ms: i32) {
        if b_on_null_device {
            if self.null_device_entered_at == 0.0 {
                self.null_device_entered_at = now_sec;
            }
            let on_null_ms = (now_sec - self.null_device_entered_at) * 1000.0;
            if !self.b_null_render_reported
                && !self.b_device_lost_reported
                && on_null_ms >= f64::from(eff_null_ms)
                && self.events_this_session < self.config.max_events_per_session
            {
                let rep = self.make_report(
                    EAudioDeviceHealthReason::NullRenderFallback,
                    on_null_ms,
                    now_sec,
                );
                self.report(rep);
                self.b_null_render_reported = true;
            }
        } else {
            if self.b_null_render_reported && !self.b_device_lost_reported {
                let on_null_ms = (now_sec - self.null_device_entered_at) * 1000.0;
                let rep =
                    self.make_report(EAudioDeviceHealthReason::Recovered, on_null_ms, now_sec);
                self.report(rep);
            }
            self.null_device_entered_at = 0.0;
            self.b_null_render_reported = false;
        }
    }

    fn update_device_lost_recovery(
        &mut self,
        now_sec: f64,
        last_exit_sec: f64,
        b_stalled: bool,
        b_on_null_device: bool,
    ) {
        if !self.b_device_lost_reported {
            return;
        }
        if !b_stalled && !b_on_null_device && last_exit_sec > self.device_lost_at {
            if self.device_lost_healthy_since == 0.0 {
                self.device_lost_healthy_since = now_sec;
            } else if (now_sec - self.device_lost_healthy_since) >= DEVICE_LOST_RECOVERY_SETTLE_SEC
            {
                let outage_ms = (self.device_lost_healthy_since - self.device_lost_at) * 1000.0;
                let rep = self.make_report(EAudioDeviceHealthReason::Recovered, outage_ms, now_sec);
                self.report(rep);
                self.b_device_lost_reported = false;
                self.device_lost_at = 0.0;
                self.device_lost_healthy_since = 0.0;
            }
        } else {
            self.device_lost_healthy_since = 0.0;
        }
    }

    fn update_corruption(&mut self, now_sec: f64) {
        let non_finite_total = self.non_finite_render_events.load(Ordering::Relaxed);
        let b_corrupt_this_tick = non_finite_total != self.last_non_finite_total;
        self.last_non_finite_total = non_finite_total;
        if b_corrupt_this_tick {
            self.clean_ticks_since_corrupt = 0;
            if !self.b_corrupt_reported
                && self.events_this_session < self.config.max_events_per_session
            {
                let rep = self.make_report(EAudioDeviceHealthReason::Corrupt, 0.0, now_sec);
                self.report(rep);
                self.b_corrupt_reported = true;
            }
        } else if self.b_corrupt_reported {
            self.clean_ticks_since_corrupt += 1;
            if self.clean_ticks_since_corrupt >= CORRUPT_REARM_CLEAN_TICKS {
                self.b_corrupt_reported = false;
                self.clean_ticks_since_corrupt = 0;
            }
        }
    }

    fn is_our_render_device(&self, device_id: &str, now_sec: f64) -> bool {
        if !self.device_snapshot.device_id.is_empty()
            && self
                .device_snapshot
                .device_id
                .eq_ignore_ascii_case(device_id)
        {
            return true;
        }
        !self.device_snapshot.previous_device_id.is_empty()
            && self
                .device_snapshot
                .previous_device_id
                .eq_ignore_ascii_case(device_id)
            && (now_sec - self.device_snapshot.device_swap_time_sec)
                <= DEVICE_LOST_SWAP_MATCH_WINDOW_SEC
    }

    fn update_device_snapshot(&mut self) {
        let mut latest = None;
        while let Some(rec) = self.deferred_device_infos.pop() {
            latest = Some(rec);
        }
        let Some(new_rec) = latest else {
            return;
        };
        if new_rec.device_id != self.device_snapshot.device_id {
            self.device_snapshot.previous_device_id = self.device_snapshot.device_id.clone();
            self.device_snapshot.device_swap_time_sec = new_rec.swap_time_sec;
        }
        self.device_snapshot.device_id = new_rec.device_id;
        self.device_snapshot.sample_rate = new_rec.sample_rate;
        self.device_snapshot.num_channels = new_rec.num_channels;
        self.device_snapshot.b_is_system_default = new_rec.b_is_system_default;
    }

    fn close_open_episodes_for_suspend(&mut self, now_sec: f64) {
        if self.b_device_lost_reported {
            let dur = (now_sec - self.device_lost_at) * 1000.0;
            let rep = self.make_report(EAudioDeviceHealthReason::Recovered, dur, now_sec);
            self.report(rep);
            return;
        }
        if self.current_state != EHealthState::Healthy && self.b_reported_current {
            let dur = if self.b_fault_onset_valid {
                (now_sec - self.fault_onset_sec) * 1000.0
            } else {
                (now_sec - self.state_entered_at) * 1000.0
            };
            let rep = self.make_report(EAudioDeviceHealthReason::Recovered, dur, now_sec);
            self.report(rep);
        }
        if self.b_null_render_reported {
            let dur = (now_sec - self.null_device_entered_at) * 1000.0;
            let rep = self.make_report(EAudioDeviceHealthReason::Recovered, dur, now_sec);
            self.report(rep);
        }
    }

    fn reset_transient_detection_state(&mut self) {
        self.force_underrun_until_sec = 0.0;
        self.b_forced_underrun_episode_active = false;
        self.b_underrun_baseline_valid = false;
        self.last_non_finite_total = self.non_finite_render_events.load(Ordering::Relaxed);
        self.current_state = EHealthState::Healthy;
        self.b_reported_current = false;
        self.b_fault_onset_valid = false;
        self.fault_onset_kind = EHealthState::Healthy;
        self.b_corrupt_reported = false;
        self.clean_ticks_since_corrupt = 0;
        self.null_device_entered_at = 0.0;
        self.b_null_render_reported = false;
        self.device_lost_at = 0.0;
        self.b_device_lost_reported = false;
        self.device_lost_healthy_since = 0.0;
    }

    fn make_report(
        &self,
        reason: EAudioDeviceHealthReason,
        duration_ms: f64,
        now_sec: f64,
    ) -> FAudioDeviceHealthReport {
        FAudioDeviceHealthReport {
            reason,
            duration_ms: duration_ms.max(0.0),
            platform_api: self.platform_api.clone(),
            device_name: String::new(),
            audio_device_id: self.device_snapshot.device_id.clone(),
            sample_rate: self.device_snapshot.sample_rate,
            num_channels: self.device_snapshot.num_channels,
            active_sources: self.active_sources_at_last_render.load(Ordering::Relaxed),
            last_buffer_peak: 0.0,
            session_time_sec: (now_sec - self.session_start_sec).max(0.0),
            b_is_synthetic: self.b_forced_underrun_episode_active,
        }
    }

    fn report(&mut self, report: FAudioDeviceHealthReport) {
        if report.reason != EAudioDeviceHealthReason::Recovered {
            self.events_this_session += 1;
        }
        self.dispatch_report(report);
    }

    fn dispatch_report(&mut self, report: FAudioDeviceHealthReport) {
        for (_, cb) in &mut self.local_listeners {
            cb(&report);
        }
        emit_global_health_report(&report);
        self.emitted_reports.push(report);
    }
}

fn emit_global_health_report(report: &FAudioDeviceHealthReport) {
    let mut bus = global_health_bus()
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    if bus.csv_enabled
        && let Some(path) = bus.csv_path.clone()
    {
        write_csv_row(&path, report, &mut bus.csv_header_written);
    }
    for (_, listener) in &mut bus.listeners {
        listener(report);
    }
}

fn write_csv_row(path: &Path, report: &FAudioDeviceHealthReport, header_written: &mut bool) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        if !*header_written {
            let _ = writeln!(file, "{}", FAudioDeviceHealthReport::csv_header());
            *header_written = true;
        }
        let ts = iso8601_utc_stub();
        let _ = writeln!(file, "{}", report.to_csv_row(&ts));
        let _ = file.flush();
    }
}

fn csv_escape(input: &str) -> String {
    let escaped = input.replace('"', "\"\"");
    format!("\"{escaped}\"")
}

fn iso8601_utc_stub() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("T{secs}Z")
}
