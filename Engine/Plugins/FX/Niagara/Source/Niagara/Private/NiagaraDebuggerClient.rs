use crate::compiled_data::ENiagaraSimTarget;
use crate::niagara_scene_proxy::ENiagaraGpuComputeTickStage;
use hashbrown::HashMap;

/// Allowlisted console commands accepted over remote debugger sessions matching `AllowedRemoteCommands`.
pub const ALLOWED_REMOTE_COMMANDS: [&str; 6] = [
    "fx.Niagara.Debug.KillSpawned",
    "fx.Niagara.Debug.SpawnComponent",
    "fx.Niagara.SystemSimulation.AllowASync",
    "fx.ParticlePerfStats.RunTest",
    "stat NiagaraBaselines",
    "stat particleperf",
];

/// Validate one trimmed command line against `ALLOWED_REMOTE_COMMANDS` with word-boundary check.
pub fn is_allowed_command(command: &str) -> bool {
    let cmd_lower = command.to_ascii_lowercase();
    for allowed in ALLOWED_REMOTE_COMMANDS {
        let allowed_lower = allowed.to_ascii_lowercase();
        if let Some(rest) = cmd_lower.strip_prefix(&allowed_lower)
            && (rest.is_empty() || rest.chars().next().is_some_and(char::is_whitespace))
        {
            return true;
        }
    }
    false
}

/// Validate a possibly multi-line remote command payload matching `IsRemoteCommandAllowed`.
pub fn is_remote_command_allowed(command: &str) -> bool {
    let mut found_any = false;
    for line in command.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        found_any = true;
        if !is_allowed_command(trimmed) {
            return false;
        }
    }
    found_any
}

/// Playback mode forwarded by the debugger HUD matching `ENiagaraDebugPlaybackMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraDebugPlaybackMode {
    #[default]
    Play,
    Loop,
    Paused,
    Step,
}

/// Debug HUD settings packet matching `FNiagaraDebugHUDSettingsData`.
#[derive(Clone, Debug, PartialEq)]
pub struct FNiagaraDebugHudSettingsData {
    pub enabled: bool,
    pub playback_mode: ENiagaraDebugPlaybackMode,
    pub playback_rate_enabled: bool,
    pub playback_rate: f32,
    pub loop_enabled: bool,
    pub loop_time_enabled: bool,
    pub loop_time: f32,
    pub playback_step_frames: u32,
}

impl Default for FNiagaraDebugHudSettingsData {
    /// Construct default disabled debug HUD settings.
    fn default() -> Self {
        Self {
            enabled: false,
            playback_mode: ENiagaraDebugPlaybackMode::Play,
            playback_rate_enabled: false,
            playback_rate: 1.0,
            loop_enabled: false,
            loop_time_enabled: false,
            loop_time: 0.0,
            playback_step_frames: 0,
        }
    }
}

/// Effective playback settings applied to world managers by `UpdateDebugHUDSettings`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FAppliedDebugPlaybackSettings {
    pub playback_mode: ENiagaraDebugPlaybackMode,
    pub playback_rate: f32,
    pub loop_enabled: bool,
    pub step_frames: u32,
    pub global_loop_time: f32,
}

/// Outliner capture request matching `FNiagaraOutlinerCaptureSettings`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraOutlinerCaptureSettings {
    pub trigger_capture: bool,
    pub capture_delay_frames: u32,
    pub gather_perf_data: bool,
}

/// Per-emitter outliner snapshot matching `FNiagaraOutlinerEmitterInstanceData`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraOutlinerEmitterInstanceData {
    pub emitter_name: String,
    pub sim_target: ENiagaraSimTarget,
    pub num_particles: u32,
    pub requires_persistent_ids: bool,
    pub is_lightweight: bool,
}

/// Per-system-instance outliner snapshot matching `FNiagaraOutlinerSystemInstanceData`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNiagaraOutlinerSystemInstanceData {
    pub component_name: String,
    pub gpu_tick_stage: ENiagaraGpuComputeTickStage,
    pub lwc_tile: [f32; 3],
    pub is_solo: bool,
    pub emitters: Vec<FNiagaraOutlinerEmitterInstanceData>,
}

/// Captured outliner tree grouped by world and system matching `FNiagaraOutlinerData`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraOutlinerData {
    pub world_systems: HashMap<String, HashMap<String, Vec<FNiagaraOutlinerSystemInstanceData>>>,
}

impl FNiagaraOutlinerData {
    /// Insert an instance entry under `(world_name, system_name)` matching `FindOrAddOutlinerSystemData`.
    pub fn add_instance(
        &mut self,
        world_name: Option<&str>,
        system_name: Option<&str>,
        entry: FNiagaraOutlinerSystemInstanceData,
    ) {
        let world_key = world_name.unwrap_or("Null World").to_string();
        let sys_key = system_name.unwrap_or("Null System").to_string();
        self.world_systems
            .entry(world_key)
            .or_default()
            .entry(sys_key)
            .or_default()
            .push(entry);
    }
}

/// Simple client info summary matching `FNiagaraSimpleClientInfo`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraSimpleClientInfo {
    pub systems: Vec<String>,
    pub actors: Vec<String>,
    pub components: Vec<String>,
    pub emitters: Vec<String>,
    pub effect_types: Vec<String>,
}

/// SimCache capture request matching `FNiagaraSystemSimCacheCaptureRequest`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraSystemSimCacheCaptureRequest {
    pub component_name: String,
    pub capture_delay_frames: u32,
    pub capture_frames: u32,
}

/// Stateful per-component SimCache capture job matching `FNiagaraSimCacheCaptureInfo`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraSimCacheCaptureInfo {
    pub request: FNiagaraSystemSimCacheCaptureRequest,
    pub component_valid: bool,
    pub processed_frames: u32,
    pub started: bool,
    pub ended: bool,
    pub captured_frames: u32,
}

impl FNiagaraSimCacheCaptureInfo {
    /// Advance one frame of the delay+capture pipeline matching `FNiagaraSimCacheCaptureInfo::Process`.
    pub fn process(&mut self) -> bool {
        if !self.component_valid
            || self.processed_frames
                >= self.request.capture_delay_frames + self.request.capture_frames
        {
            if self.started {
                self.ended = true;
            }
            return true;
        }
        if self.processed_frames >= self.request.capture_delay_frames {
            if self.processed_frames == self.request.capture_delay_frames {
                self.started = true;
            }
            self.captured_frames += 1;
        }
        self.processed_frames += 1;
        false
    }
}

/// Remote Niagara debugger client state machine matching UE `FNiagaraDebuggerClient`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraDebuggerClient {
    pub session_id: u64,
    pub instance_id: u64,
    pub instance_name: String,
    pub connection_sender_id: Option<u64>,
    pub outliner_settings: FNiagaraOutlinerCaptureSettings,
    pub outliner_countdown: u32,
    pub perf_stats_listener_active: bool,
    pub executed_commands: Vec<String>,
    pub sim_cache_captures: Vec<FNiagaraSimCacheCaptureInfo>,
    pub completed_sim_caches: Vec<FNiagaraSimCacheCaptureInfo>,
    pub outliner_captures_completed: u32,
    pub dropped_connections: u32,
}

impl FNiagaraDebuggerClient {
    /// Create a client bound to `(session_id, instance_id, instance_name)`.
    pub fn new(session_id: u64, instance_id: u64, instance_name: impl Into<String>) -> Self {
        Self {
            session_id,
            instance_id,
            instance_name: instance_name.into(),
            ..Default::default()
        }
    }

    /// Handle incoming connection request, replacing any existing connection matching `HandleConnectionRequestMessage`.
    pub fn handle_connection_request(
        &mut self,
        session_id: u64,
        instance_id: u64,
        sender_id: u64,
    ) -> bool {
        if session_id != self.session_id || instance_id != self.instance_id {
            return false;
        }
        if self.connection_sender_id.is_some() {
            self.dropped_connections += 1;
            self.close_connection();
        }
        self.connection_sender_id = Some(sender_id);
        true
    }

    /// Close active connection only if sender matches matching `HandleConnectionClosedMessage`.
    pub fn handle_connection_closed(
        &mut self,
        session_id: u64,
        instance_id: u64,
        sender_id: u64,
    ) -> bool {
        if session_id == self.session_id
            && instance_id == self.instance_id
            && self.connection_sender_id == Some(sender_id)
        {
            self.connection_sender_id = None;
            return true;
        }
        false
    }

    /// Close any open connection matching `CloseConnection`.
    pub fn close_connection(&mut self) {
        self.connection_sender_id = None;
    }

    /// Validate sender and remote allowlist before executing a console command (`HandleExecConsoleCommandMessage`).
    pub fn handle_exec_console_command(&mut self, sender_id: u64, command: &str) -> bool {
        if self.connection_sender_id != Some(sender_id) {
            return false;
        }
        if !is_remote_command_allowed(command) {
            return false;
        }
        self.executed_commands.push(command.to_string());
        true
    }

    /// Derive effective playback settings and global loop CVar matching `UpdateDebugHUDSettings`.
    pub fn update_debug_hud_settings(
        &mut self,
        msg: &FNiagaraDebugHudSettingsData,
    ) -> FAppliedDebugPlaybackSettings {
        let playback_mode = if msg.enabled {
            msg.playback_mode
        } else {
            ENiagaraDebugPlaybackMode::Play
        };
        let playback_rate = if msg.enabled && msg.playback_rate_enabled {
            msg.playback_rate
        } else {
            1.0
        };
        let loop_enabled = msg.enabled && msg.loop_enabled;
        let step_frames = if msg.enabled {
            msg.playback_step_frames
        } else {
            0
        };
        let global_loop_time = if msg.enabled && msg.loop_enabled && msg.loop_time_enabled {
            msg.loop_time
        } else {
            0.0
        };
        self.executed_commands.push(format!(
            "fx.Niagara.Debug.GlobalLoopTime {global_loop_time:.3}"
        ));
        FAppliedDebugPlaybackSettings {
            playback_mode,
            playback_rate,
            loop_enabled,
            step_frames,
            global_loop_time,
        }
    }

    /// Schedule or immediately run an outliner capture matching `UpdateOutlinerSettings`.
    pub fn update_outliner_settings(&mut self, settings: FNiagaraOutlinerCaptureSettings) -> bool {
        self.outliner_settings = settings;
        if !settings.trigger_capture || self.outliner_countdown > 0 {
            return false;
        }
        if settings.gather_perf_data {
            self.perf_stats_listener_active = true;
        }
        if settings.capture_delay_frames == 0 {
            self.update_outliner();
        } else {
            self.outliner_countdown = settings.capture_delay_frames;
        }
        true
    }

    /// Advance outliner countdown and capture once it reaches zero matching `UpdateOutliner`.
    pub fn update_outliner(&mut self) -> bool {
        if self.outliner_countdown > 0 {
            self.outliner_countdown -= 1;
            return true;
        }
        self.outliner_captures_completed += 1;
        self.perf_stats_listener_active = false;
        false
    }

    /// Queue a SimCache capture when a matching component exists matching `SimCacheCaptureRequest`.
    pub fn sim_cache_capture_request(
        &mut self,
        request: FNiagaraSystemSimCacheCaptureRequest,
        known_components: &[&str],
    ) -> bool {
        if !known_components.contains(&request.component_name.as_str()) {
            return false;
        }
        self.sim_cache_captures.push(FNiagaraSimCacheCaptureInfo {
            request,
            component_valid: true,
            processed_frames: 0,
            started: false,
            ended: false,
            captured_frames: 0,
        });
        true
    }

    /// Process active SimCache captures matching `FNiagaraDebuggerClient::Tick`.
    pub fn tick(&mut self) {
        let mut i = 0;
        while i < self.sim_cache_captures.len() {
            if self.sim_cache_captures[i].process() {
                let done = self.sim_cache_captures.remove(i);
                self.completed_sim_caches.push(done);
            } else {
                i += 1;
            }
        }
    }
}
