use crate::niagara_data_interface_platform_set::FNiagaraPlatformSetMask;

/// Default number of frames between runtime perf samples (`GNumFramesBetweenRuntimePerfSamples`).
pub const DEFAULT_FRAMES_BETWEEN_PERF_SAMPLES: i32 = 5;

/// Default cycle history window size (`GNiagaraRuntimeCycleHistorySize`).
pub const DEFAULT_RUNTIME_CYCLE_HISTORY_SIZE: i32 = 15;

/// Baseline schema version matching `UNiagaraEffectType::CurrentPerfBaselineVersion`.
pub const CURRENT_PERF_BASELINE_VERSION: [u32; 4] =
    [0xD854_D103, 0x87C1_7A44, 0x87CA_4524, 0x5F72_FBC2];

/// Scalability update cadence matching `ENiagaraScalabilityUpdateFrequency`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraEffectTypeUpdateFrequency {
    #[default]
    SpawnOnly,
    Low,
    Medium,
    High,
    Continuous,
}

/// Reaction taken when an instance is culled matching `ENiagaraCullReaction`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraEffectTypeCullReaction {
    Deactivate,
    #[default]
    DeactivateImmediate,
    DeactivateResume,
    DeactivateImmediateResume,
    PauseResume,
}

/// Cull proxy mode matching `ENiagaraCullProxyMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraEffectTypeCullProxyMode {
    #[default]
    None,
    InstancedRendered,
}

/// Linear budget ramp matching `FNiagaraLinearRamp`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FNiagaraBudgetLinearRamp {
    pub start_x: f32,
    pub start_y: f32,
    pub end_x: f32,
    pub end_y: f32,
}

impl FNiagaraBudgetLinearRamp {
    /// Default UE budget scale ramp `(0.5, 1.0, 1.0, 0.5)`.
    pub const DEFAULT_BUDGET_SCALE: Self = Self {
        start_x: 0.5,
        start_y: 1.0,
        end_x: 1.0,
        end_y: 0.5,
    };

    /// Evaluate the clamped linear ramp at `x`.
    pub fn evaluate(self, x: f32) -> f32 {
        let span = self.end_x - self.start_x;
        if span.abs() <= 1e-6 {
            return if x < self.start_x {
                self.start_y
            } else {
                self.end_y
            };
        }
        let alpha = ((x - self.start_x) / span).clamp(0.0, 1.0);
        self.start_y + (self.end_y - self.start_y) * alpha
    }
}

/// Global budget scaling settings matching `FNiagaraGlobalBudgetScaling`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FNiagaraGlobalBudgetScaling {
    pub cull_by_global_budget: bool,
    pub scale_max_distance_by_global_budget_use: bool,
    pub scale_max_instance_count_by_global_budget_use: bool,
    pub scale_system_instance_count_by_global_budget_use: bool,
    pub max_global_budget_usage: f32,
    pub max_distance_scale_by_global_budget_use: FNiagaraBudgetLinearRamp,
    pub max_instance_count_scale_by_global_budget_use: FNiagaraBudgetLinearRamp,
    pub max_system_instance_count_scale_by_global_budget_use: FNiagaraBudgetLinearRamp,
}

impl Default for FNiagaraGlobalBudgetScaling {
    /// Construct UE defaults matching `FNiagaraGlobalBudgetScaling::FNiagaraGlobalBudgetScaling`.
    fn default() -> Self {
        Self {
            cull_by_global_budget: false,
            scale_max_distance_by_global_budget_use: false,
            scale_max_instance_count_by_global_budget_use: false,
            scale_system_instance_count_by_global_budget_use: false,
            max_global_budget_usage: 1.0,
            max_distance_scale_by_global_budget_use: FNiagaraBudgetLinearRamp::DEFAULT_BUDGET_SCALE,
            max_instance_count_scale_by_global_budget_use:
                FNiagaraBudgetLinearRamp::DEFAULT_BUDGET_SCALE,
            max_system_instance_count_scale_by_global_budget_use:
                FNiagaraBudgetLinearRamp::DEFAULT_BUDGET_SCALE,
        }
    }
}

/// Visibility culling settings matching `FNiagaraSystemVisibilityCullingSettings`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FNiagaraSystemVisibilityCullingSettings {
    pub cull_when_not_rendered: bool,
    pub cull_by_view_frustum: bool,
    pub allow_pre_culling_by_view_frustum: bool,
    pub max_time_outside_view_frustum: f32,
    pub max_time_without_render: f32,
}

impl Default for FNiagaraSystemVisibilityCullingSettings {
    /// Construct UE defaults matching `FNiagaraSystemVisibilityCullingSettings`.
    fn default() -> Self {
        Self {
            cull_when_not_rendered: false,
            cull_by_view_frustum: false,
            allow_pre_culling_by_view_frustum: false,
            max_time_outside_view_frustum: 1.0,
            max_time_without_render: 1.0,
        }
    }
}

/// System scalability entry matching `FNiagaraSystemScalabilitySettings`.
#[derive(Clone, Debug, PartialEq)]
pub struct FNiagaraEffectSystemScalabilitySettings {
    pub platforms: FNiagaraPlatformSetMask,
    pub cull_by_distance: bool,
    pub cull_max_instance_count: bool,
    pub cull_per_system_max_instance_count: bool,
    pub max_distance: f32,
    pub max_instances: i32,
    pub max_system_instances: i32,
    pub visibility_culling: FNiagaraSystemVisibilityCullingSettings,
    pub budget_scaling: FNiagaraGlobalBudgetScaling,
    pub cull_proxy_mode: ENiagaraEffectTypeCullProxyMode,
    pub max_system_proxies: i32,
}

impl Default for FNiagaraEffectSystemScalabilitySettings {
    /// Construct cleared defaults matching `FNiagaraSystemScalabilitySettings::Clear`.
    fn default() -> Self {
        Self {
            platforms: FNiagaraPlatformSetMask::default(),
            cull_by_distance: false,
            cull_max_instance_count: false,
            cull_per_system_max_instance_count: false,
            max_distance: 0.0,
            max_instances: 0,
            max_system_instances: 0,
            visibility_culling: FNiagaraSystemVisibilityCullingSettings::default(),
            budget_scaling: FNiagaraGlobalBudgetScaling::default(),
            cull_proxy_mode: ENiagaraEffectTypeCullProxyMode::None,
            max_system_proxies: 32,
        }
    }
}

impl FNiagaraEffectSystemScalabilitySettings {
    /// Migrate deprecated visibility fields matching `FNiagaraSystemScalabilitySettings::PostLoad`.
    pub fn post_load_migrate_legacy_visibility(
        &mut self,
        legacy_cull_by_max_time: bool,
        legacy_max_time_without_render: f32,
    ) {
        self.visibility_culling.cull_when_not_rendered = legacy_cull_by_max_time;
        self.visibility_culling.max_time_without_render = legacy_max_time_without_render;
    }
}

/// Emitter scalability entry matching `FNiagaraEmitterScalabilitySettings`.
#[derive(Clone, Debug, PartialEq)]
pub struct FNiagaraEffectEmitterScalabilitySettings {
    pub platforms: FNiagaraPlatformSetMask,
    pub scale_spawn_count: bool,
    pub spawn_count_scale: f32,
}

impl Default for FNiagaraEffectEmitterScalabilitySettings {
    /// Construct cleared defaults matching `FNiagaraEmitterScalabilitySettings::Clear`.
    fn default() -> Self {
        Self {
            platforms: FNiagaraPlatformSetMask::default(),
            scale_spawn_count: false,
            spawn_count_scale: 1.0,
        }
    }
}

/// Managed instance input evaluated by significance handlers.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FEffectSignificanceManagedEntry {
    pub preview_lod_distance: Option<f32>,
    pub lod_distance: f32,
    pub age: f32,
}

/// Per-instance scalability state updated by significance handlers.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FEffectSignificanceState {
    pub system_data_index: usize,
    pub culled: bool,
    pub dirty: bool,
    pub significance: f32,
}

/// System-level flags queried by significance handlers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FEffectSignificanceSystemData {
    pub needs_significance_for_active_or_dirty: bool,
    pub needs_significance_for_culled: bool,
}

/// Significance ranking policy matching `UNiagaraSignificanceHandlerDistance` and `Age`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ENiagaraSignificanceHandlerKind {
    Distance,
    Age,
}

impl ENiagaraSignificanceHandlerKind {
    /// Compute significance scores and output indices matching `CalculateSignificance`.
    pub fn calculate_significance(
        self,
        entries: &[FEffectSignificanceManagedEntry],
        out_states: &mut [FEffectSignificanceState],
        system_data: &[FEffectSignificanceSystemData],
        out_indices: &mut Vec<usize>,
    ) {
        for (idx, (entry, state)) in entries.iter().zip(out_states.iter_mut()).enumerate() {
            let sys = system_data
                .get(state.system_data_index)
                .copied()
                .unwrap_or_default();
            let add_index = (sys.needs_significance_for_active_or_dirty
                && (!state.culled || state.dirty))
                || sys.needs_significance_for_culled;

            match self {
                Self::Distance => {
                    if state.culled && !sys.needs_significance_for_culled {
                        state.significance = 0.0;
                    } else {
                        let dist = entry.preview_lod_distance.unwrap_or(entry.lod_distance);
                        state.significance = if dist > 0.0 { 1.0 / dist } else { 0.0 };
                    }
                }
                Self::Age => {
                    if state.culled {
                        state.significance = 0.0;
                    } else {
                        state.significance = if entry.age > 0.0 {
                            1.0 / entry.age
                        } else {
                            0.0
                        };
                    }
                }
            }
            if add_index {
                out_indices.push(idx);
            }
        }
    }
}

/// Performance baseline statistics stored on `UNiagaraEffectType`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNiagaraPerfBaselineStats {
    pub per_instance_avg_gt_ms: f32,
    pub per_instance_avg_rt_ms: f32,
    pub per_instance_max_gt_ms: f32,
    pub per_instance_max_rt_ms: f32,
}

/// CSV profiling stat names lazily populated by `PopulatePerfStatNames`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FEffectTypeCsvStatNames {
    pub total: String,
    pub gt_only: String,
    pub rt: String,
    pub gpu: String,
    pub count: String,
}

/// Niagara effect type asset governing scalability, significance, and baselines (`UNiagaraEffectType`).
#[derive(Clone, Debug)]
pub struct UNiagaraEffectType {
    pub name: String,
    pub update_frequency: ENiagaraEffectTypeUpdateFrequency,
    pub cull_reaction: ENiagaraEffectTypeCullReaction,
    pub significance_handler: Option<ENiagaraSignificanceHandlerKind>,
    pub system_scalability_settings: Vec<FNiagaraEffectSystemScalabilitySettings>,
    pub emitter_scalability_settings: Vec<FNiagaraEffectEmitterScalabilitySettings>,
    pub num_instances: i32,
    pub new_systems_since_last_scalability_update: bool,
    pub perf_baseline_version: Option<[u32; 4]>,
    pub perf_baseline_stats: FNiagaraPerfBaselineStats,
    pub csv_stats: FEffectTypeCsvStatNames,
}

impl Default for UNiagaraEffectType {
    /// Construct an effect type with UE defaults.
    fn default() -> Self {
        Self {
            name: String::new(),
            update_frequency: ENiagaraEffectTypeUpdateFrequency::SpawnOnly,
            cull_reaction: ENiagaraEffectTypeCullReaction::DeactivateImmediate,
            significance_handler: None,
            system_scalability_settings: Vec::new(),
            emitter_scalability_settings: Vec::new(),
            num_instances: 0,
            new_systems_since_last_scalability_update: false,
            perf_baseline_version: None,
            perf_baseline_stats: FNiagaraPerfBaselineStats::default(),
            csv_stats: FEffectTypeCsvStatNames::default(),
        }
    }
}

impl UNiagaraEffectType {
    /// Initialize legacy significance handler default on post-load (`PostLoad`).
    pub fn post_load_init_legacy_significance(&mut self) {
        self.significance_handler = match self.update_frequency {
            ENiagaraEffectTypeUpdateFrequency::SpawnOnly => None,
            _ => Some(ENiagaraSignificanceHandlerKind::Distance),
        };
    }

    /// Return the first active system scalability entry matching `GetActiveSystemScalabilitySettings`.
    pub fn get_active_system_scalability_settings(
        &self,
        quality_level: u32,
        profile_name: &str,
    ) -> FNiagaraEffectSystemScalabilitySettings {
        for s in &self.system_scalability_settings {
            if s.platforms.is_active(quality_level, profile_name) {
                return s.clone();
            }
        }
        FNiagaraEffectSystemScalabilitySettings::default()
    }

    /// Return the first active emitter scalability entry matching `GetActiveEmitterScalabilitySettings`.
    pub fn get_active_emitter_scalability_settings(
        &self,
        quality_level: u32,
        profile_name: &str,
    ) -> FNiagaraEffectEmitterScalabilitySettings {
        for s in &self.emitter_scalability_settings {
            if s.platforms.is_active(quality_level, profile_name) {
                return s.clone();
            }
        }
        FNiagaraEffectEmitterScalabilitySettings::default()
    }

    /// Lazily populate per-effect-type CSV stat names matching `PopulatePerfStatNames`.
    pub fn populate_perf_stat_names(&mut self) {
        if self.csv_stats.total.is_empty() {
            self.csv_stats.total = format!("FXType_Total/{}", self.name);
            self.csv_stats.gt_only = format!("FXType_GTOnly/{}", self.name);
            self.csv_stats.rt = format!("FXType_RT/{}", self.name);
            self.csv_stats.gpu = format!("FXType_GPU/{}", self.name);
            self.csv_stats.count = format!("FXType_Count/{}", self.name);
        }
    }

    /// Store newly captured baseline stats and stamp version (`UpdatePerfBaselineStats`).
    pub fn update_perf_baseline_stats(&mut self, stats: FNiagaraPerfBaselineStats) {
        self.perf_baseline_stats = stats;
        self.perf_baseline_version = Some(CURRENT_PERF_BASELINE_VERSION);
    }

    /// Invalidate cached baseline stats (`InvalidatePerfBaseline`).
    pub fn invalidate_perf_baseline(&mut self) {
        self.perf_baseline_version = None;
        self.perf_baseline_stats = FNiagaraPerfBaselineStats::default();
    }

    /// Return true when cached baseline matches `CURRENT_PERF_BASELINE_VERSION`.
    pub fn is_perf_baseline_valid(&self) -> bool {
        self.perf_baseline_version == Some(CURRENT_PERF_BASELINE_VERSION)
    }
}
