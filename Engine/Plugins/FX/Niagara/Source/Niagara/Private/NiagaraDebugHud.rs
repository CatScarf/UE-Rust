use std::collections::VecDeque;

/// Debug HUD font size matching `ENiagaraDebugHudFont`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraDebugHudFont {
    #[default]
    Small = 0,
    Normal = 1,
}

/// Debug HUD verbosity level matching `ENiagaraDebugHudVerbosity`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraDebugHudVerbosity {
    #[default]
    None = 0,
    Basic = 1,
    Verbose = 2,
}

/// Overview display mode matching `ENiagaraDebugHUDOverviewMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraDebugHudOverviewMode {
    #[default]
    Overview = 0,
    Scalability = 1,
    Performance = 2,
    PerformanceGraph = 3,
    GpuComputePerformance = 4,
}

/// Performance graph vertical axis mode matching `ENiagaraDebugHUDPerfGraphMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraDebugHudPerfGraphMode {
    #[default]
    GameThread = 0,
    RenderThread = 1,
    Gpu = 2,
}

/// Single watched variable entry matching `FNiagaraDebugHUDVariable`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FNiagaraDebugHudVariable {
    pub enabled: bool,
    pub name: String,
}

impl FNiagaraDebugHudVariable {
    /// Parse a comma-separated list of debug HUD variable patterns (`InitFromString`).
    pub fn init_from_string(arg: &str) -> Vec<Self> {
        arg.split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| Self {
                enabled: true,
                name: s.to_string(),
            })
            .collect()
    }
}

/// Configuration state matching `FNiagaraDebugHUDSettingsData`.
#[derive(Clone, Debug, PartialEq)]
pub struct FNiagaraDebugHudSettingsData {
    pub hud_enabled: bool,
    pub overview_enabled: bool,
    pub overview_mode: ENiagaraDebugHudOverviewMode,
    pub overview_font: ENiagaraDebugHudFont,
    pub overview_location: [f32; 2],
    pub filters_enabled: bool,
    pub system_filter_enabled: bool,
    pub system_filter: String,
    pub effect_type_filter_enabled: bool,
    pub effect_type_filter: String,
    pub emitter_filter_enabled: bool,
    pub emitter_filter: String,
    pub actor_filter_enabled: bool,
    pub actor_filter: String,
    pub component_filter_enabled: bool,
    pub component_filter: String,
    pub validation_enabled: bool,
    pub validate_system_simulation_data_buffers: bool,
    pub validate_particle_data_buffers: bool,
    pub validation_log_errors: bool,
    pub validation_attribute_display_truncate: i32,
    pub show_registered_components: bool,
    pub show_global_budget_info: bool,
    pub perf_graph_mode: ENiagaraDebugHudPerfGraphMode,
    pub perf_graph_time_range: f32,
    pub draw_bounds_enabled: bool,
    pub draw_bounds_wireframe: bool,
    pub draw_bounds_alpha: f32,
    pub system_show_active_only_in_world: bool,
    pub system_debug_verbosity: ENiagaraDebugHudVerbosity,
    pub system_emitter_verbosity: ENiagaraDebugHudVerbosity,
    pub data_interface_verbosity: ENiagaraDebugHudVerbosity,
    pub system_variables: Vec<FNiagaraDebugHudVariable>,
    pub enable_gpu_particle_readback: bool,
    pub particle_variables: Vec<FNiagaraDebugHudVariable>,
    pub show_particle_variables: bool,
    pub use_max_particles_to_display: bool,
    pub max_particles_to_display: i32,
    pub show_particles_variables_with_system: bool,
}

impl Default for FNiagaraDebugHudSettingsData {
    /// Construct default HUD settings matching UE `FNiagaraDebugHUDSettingsData`.
    fn default() -> Self {
        Self {
            hud_enabled: false,
            overview_enabled: true,
            overview_mode: ENiagaraDebugHudOverviewMode::Overview,
            overview_font: ENiagaraDebugHudFont::Normal,
            overview_location: [32.0, 32.0],
            filters_enabled: true,
            system_filter_enabled: false,
            system_filter: String::new(),
            effect_type_filter_enabled: false,
            effect_type_filter: String::new(),
            emitter_filter_enabled: false,
            emitter_filter: String::new(),
            actor_filter_enabled: false,
            actor_filter: String::new(),
            component_filter_enabled: false,
            component_filter: String::new(),
            validation_enabled: false,
            validate_system_simulation_data_buffers: false,
            validate_particle_data_buffers: false,
            validation_log_errors: false,
            validation_attribute_display_truncate: 0,
            show_registered_components: false,
            show_global_budget_info: false,
            perf_graph_mode: ENiagaraDebugHudPerfGraphMode::GameThread,
            perf_graph_time_range: 1000.0,
            draw_bounds_enabled: false,
            draw_bounds_wireframe: true,
            draw_bounds_alpha: 0.2,
            system_show_active_only_in_world: true,
            system_debug_verbosity: ENiagaraDebugHudVerbosity::None,
            system_emitter_verbosity: ENiagaraDebugHudVerbosity::None,
            data_interface_verbosity: ENiagaraDebugHudVerbosity::None,
            system_variables: Vec::new(),
            enable_gpu_particle_readback: false,
            particle_variables: Vec::new(),
            show_particle_variables: false,
            use_max_particles_to_display: false,
            max_particles_to_display: 0,
            show_particles_variables_with_system: false,
        }
    }
}

/// Per-system snapshot evaluated for HUD filtering and overview display.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FDebugHudSystemSummary {
    pub system_name: String,
    pub effect_type_name: Option<String>,
    pub actor_name: String,
    pub component_name: String,
    pub active_instances: u32,
    pub active_particles: u32,
    pub gt_microseconds: f32,
    pub rt_microseconds: f32,
    pub gpu_microseconds: f32,
}

/// Niagara runtime debug HUD controller matching `FNiagaraDebugHud`.
#[derive(Clone, Debug)]
pub struct FNiagaraDebugHud {
    pub settings: FNiagaraDebugHudSettingsData,
    pub perf_graph_history: VecDeque<[f32; 3]>,
    pub max_perf_graph_samples: usize,
    pub validation_messages: Vec<String>,
}

impl Default for FNiagaraDebugHud {
    /// Construct a debug HUD with a 128-frame rolling performance graph buffer.
    fn default() -> Self {
        Self {
            settings: FNiagaraDebugHudSettingsData::default(),
            perf_graph_history: VecDeque::new(),
            max_perf_graph_samples: 128,
            validation_messages: Vec::new(),
        }
    }
}

impl FNiagaraDebugHud {
    /// Execute shorthand `NiagaraDebugHud [mode]` console command (`CmdNiagaraDebugHud`).
    pub fn execute_quick_toggle(&mut self, mode_arg: Option<i32>) {
        match mode_arg {
            None => {
                let currently_on = self.settings.hud_enabled && self.settings.overview_enabled;
                self.settings.hud_enabled = true;
                self.settings.overview_enabled = !currently_on;
                self.settings.overview_mode = ENiagaraDebugHudOverviewMode::Overview;
            }
            Some(mode) => {
                self.settings.hud_enabled = true;
                self.settings.overview_enabled = mode > 0;
                self.settings.overview_mode = overview_mode_from_i32((mode - 1).clamp(0, 4));
            }
        }
    }

    /// Apply `fx.Niagara.Debug.Hud` `Key=Value` arguments and return unknown arguments (`CmdDebugHud`).
    pub fn execute_console_args(&mut self, args: &[&str]) -> Vec<String> {
        let mut unknown = Vec::new();
        for &raw in args {
            if let Some(v) = raw.strip_prefix("Enabled=") {
                self.settings.hud_enabled = parse_i32(v) != 0;
            } else if let Some(v) = raw.strip_prefix("ValidationEnabled=") {
                self.settings.validation_enabled = parse_i32(v) != 0;
            } else if let Some(v) = raw.strip_prefix("ValidateSystemSimulationDataBuffers=") {
                self.settings.validate_system_simulation_data_buffers = parse_i32(v) != 0;
            } else if let Some(v) = raw.strip_prefix("ValidateParticleDataBuffers=") {
                self.settings.validate_particle_data_buffers = parse_i32(v) != 0;
            } else if let Some(v) = raw.strip_prefix("ValidationLogErrors=") {
                self.settings.validation_log_errors = parse_i32(v) != 0;
            } else if let Some(v) = raw.strip_prefix("ValidationAttributeDisplayTruncate=") {
                self.settings.validation_attribute_display_truncate = parse_i32(v);
            } else if let Some(v) = raw.strip_prefix("OverviewEnabled=") {
                self.settings.overview_enabled = parse_i32(v) != 0;
            } else if let Some(v) = raw.strip_prefix("OverviewMode=") {
                self.settings.overview_mode = overview_mode_from_i32(parse_i32(v).clamp(0, 4));
            } else if let Some(v) = raw.strip_prefix("OverviewLocation=") {
                self.settings.overview_location = parse_vec2f(v, self.settings.overview_location);
            } else if let Some(v) = raw.strip_prefix("FiltersEnabled=") {
                self.settings.filters_enabled = parse_i32(v) != 0;
            } else if let Some(v) = raw.strip_prefix("SystemFilter=") {
                self.settings.system_filter = v.to_string();
                self.settings.system_filter_enabled = !v.is_empty();
            } else if let Some(v) = raw.strip_prefix("EffectTypeFilter=") {
                self.settings.effect_type_filter = v.to_string();
                self.settings.effect_type_filter_enabled = !v.is_empty();
            } else if let Some(v) = raw.strip_prefix("EmitterFilter=") {
                self.settings.emitter_filter = v.to_string();
                self.settings.emitter_filter_enabled = !v.is_empty();
            } else if let Some(v) = raw.strip_prefix("ActorFilter=") {
                self.settings.actor_filter = v.to_string();
                self.settings.actor_filter_enabled = !v.is_empty();
            } else if let Some(v) = raw.strip_prefix("ComponentFilter=") {
                self.settings.component_filter = v.to_string();
                self.settings.component_filter_enabled = !v.is_empty();
            } else if let Some(v) = raw.strip_prefix("OverviewFont=") {
                self.settings.overview_font = font_from_i32(parse_i32(v));
            } else if let Some(v) = raw.strip_prefix("PerfGraphMode=") {
                self.settings.perf_graph_mode = perf_graph_mode_from_i32(parse_i32(v).clamp(0, 2));
            } else if let Some(v) = raw.strip_prefix("PerfGraphTimeRange=") {
                self.settings.perf_graph_time_range = v.parse::<f32>().unwrap_or(1000.0);
            } else if let Some(v) = raw.strip_prefix("DrawBoundsEnabled=") {
                self.settings.draw_bounds_enabled = parse_i32(v) != 0;
            } else if let Some(v) = raw.strip_prefix("SystemDebugVerbosity=") {
                self.settings.system_debug_verbosity = verbosity_from_i32(parse_i32(v));
            } else if let Some(v) = raw.strip_prefix("SystemVariables=") {
                self.settings.system_variables = FNiagaraDebugHudVariable::init_from_string(v);
            } else if let Some(v) = raw.strip_prefix("ParticleVariables=") {
                self.settings.particle_variables = FNiagaraDebugHudVariable::init_from_string(v);
            } else if let Some(v) = raw.strip_prefix("MaxParticlesToDisplay=") {
                let m = parse_i32(v).max(0);
                self.settings.max_particles_to_display = m;
                self.settings.use_max_particles_to_display = m > 0;
            } else {
                unknown.push(raw.to_string());
            }
        }
        unknown
    }

    /// Evaluate whether a system summary passes active HUD wildcard filters.
    pub fn passes_filters(&self, summary: &FDebugHudSystemSummary) -> bool {
        if !self.settings.filters_enabled {
            return true;
        }
        if self.settings.system_filter_enabled
            && !self.settings.system_filter.is_empty()
            && !matches_wildcard(&summary.system_name, &self.settings.system_filter)
        {
            return false;
        }
        if self.settings.effect_type_filter_enabled && !self.settings.effect_type_filter.is_empty()
        {
            let Some(ref et) = summary.effect_type_name else {
                return false;
            };
            if !matches_wildcard(et, &self.settings.effect_type_filter) {
                return false;
            }
        }
        if self.settings.actor_filter_enabled
            && !self.settings.actor_filter.is_empty()
            && !matches_wildcard(&summary.actor_name, &self.settings.actor_filter)
        {
            return false;
        }
        if self.settings.component_filter_enabled
            && !self.settings.component_filter.is_empty()
            && !matches_wildcard(&summary.component_name, &self.settings.component_filter)
        {
            return false;
        }
        true
    }

    /// Return variable names matching any enabled HUD variable wildcard (`FindVariablesByWildcard`).
    pub fn match_watched_variables<'a>(
        variable_names: &'a [&'a str],
        debug_vars: &[FNiagaraDebugHudVariable],
    ) -> Vec<&'a str> {
        let mut matched = Vec::new();
        for &name in variable_names {
            if debug_vars
                .iter()
                .any(|dv| dv.enabled && !dv.name.is_empty() && matches_wildcard(name, &dv.name))
            {
                matched.push(name);
            }
        }
        matched
    }

    /// Append a `(GT, RT, GPU)` microsecond sample into the rolling performance graph.
    pub fn record_perf_sample(&mut self, gt_us: f32, rt_us: f32, gpu_us: f32) {
        if self.perf_graph_history.len() >= self.max_perf_graph_samples {
            self.perf_graph_history.pop_front();
        }
        self.perf_graph_history.push_back([gt_us, rt_us, gpu_us]);
    }
}

/// Case-insensitive wildcard matcher supporting `*` and `?` matching UE `FString::MatchesWildcard`.
pub fn matches_wildcard(text: &str, pattern: &str) -> bool {
    let t: Vec<char> = text.to_ascii_lowercase().chars().collect();
    let p: Vec<char> = pattern.to_ascii_lowercase().chars().collect();
    let (mut ti, mut pi) = (0usize, 0usize);
    let (mut star_pi, mut match_ti) = (None, 0usize);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            ti += 1;
            pi += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_pi = Some(pi);
            match_ti = ti;
            pi += 1;
        } else if let Some(sp) = star_pi {
            pi = sp + 1;
            match_ti += 1;
            ti = match_ti;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// Parse an integer console argument with UE `FCString::Atoi` zero fallback.
fn parse_i32(s: &str) -> i32 {
    s.trim().parse::<i32>().unwrap_or(0)
}

/// Parse a comma-separated 2D vector matching `StringToVector2f`.
fn parse_vec2f(arg: &str, default_val: [f32; 2]) -> [f32; 2] {
    let mut parts = arg.split(',');
    let x = parts
        .next()
        .and_then(|s| s.trim().parse::<f32>().ok())
        .unwrap_or(default_val[0]);
    let y = parts
        .next()
        .and_then(|s| s.trim().parse::<f32>().ok())
        .unwrap_or(default_val[1]);
    [x, y]
}

/// Convert integer to clamped `ENiagaraDebugHudFont`.
fn font_from_i32(v: i32) -> ENiagaraDebugHudFont {
    if v <= 0 {
        ENiagaraDebugHudFont::Small
    } else {
        ENiagaraDebugHudFont::Normal
    }
}

/// Convert integer to clamped `ENiagaraDebugHudVerbosity`.
fn verbosity_from_i32(v: i32) -> ENiagaraDebugHudVerbosity {
    match v {
        v if v <= 0 => ENiagaraDebugHudVerbosity::None,
        1 => ENiagaraDebugHudVerbosity::Basic,
        _ => ENiagaraDebugHudVerbosity::Verbose,
    }
}

/// Convert clamped integer to `ENiagaraDebugHudOverviewMode`.
fn overview_mode_from_i32(v: i32) -> ENiagaraDebugHudOverviewMode {
    match v {
        0 => ENiagaraDebugHudOverviewMode::Overview,
        1 => ENiagaraDebugHudOverviewMode::Scalability,
        2 => ENiagaraDebugHudOverviewMode::Performance,
        3 => ENiagaraDebugHudOverviewMode::PerformanceGraph,
        _ => ENiagaraDebugHudOverviewMode::GpuComputePerformance,
    }
}

/// Convert clamped integer to `ENiagaraDebugHudPerfGraphMode`.
fn perf_graph_mode_from_i32(v: i32) -> ENiagaraDebugHudPerfGraphMode {
    match v {
        0 => ENiagaraDebugHudPerfGraphMode::GameThread,
        1 => ENiagaraDebugHudPerfGraphMode::RenderThread,
        _ => ENiagaraDebugHudPerfGraphMode::Gpu,
    }
}
