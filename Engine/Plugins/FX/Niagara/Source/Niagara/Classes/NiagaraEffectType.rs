use crate::niagara_platform_set::FNiagaraPlatformSet;

/// Controls how frequently an effect type evaluates scalability checks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraScalabilityUpdateFrequency {
    #[default]
    SpawnOnly,
    Low,
    Medium,
    High,
    Continuous,
}

/// Controls how a culled Niagara system reacts upon failing scalability checks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraCullReaction {
    Deactivate,
    #[default]
    DeactivateImmediate,
    DeactivateResume,
    DeactivateImmediateResume,
}

/// Controls placeholder proxy substitution when systems exceed scalability limits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraCullProxyMode {
    #[default]
    None,
    InstancedRendered,
}

/// Linear ramp mapping an input domain `[min_value, max_value]` onto `[start_value, end_value]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FNiagaraLinearRamp {
    pub min_value: f32,
    pub max_value: f32,
    pub start_value: f32,
    pub end_value: f32,
}

impl Default for FNiagaraLinearRamp {
    /// Return UE's default budget scaling ramp `(0.5, 1.0) -> (1.0, 0.5)`.
    fn default() -> Self {
        Self {
            min_value: 0.5,
            max_value: 1.0,
            start_value: 1.0,
            end_value: 0.5,
        }
    }
}

impl FNiagaraLinearRamp {
    /// Evaluate the clamped linear ramp at `input`.
    pub fn evaluate(&self, input: f32) -> f32 {
        let span = self.max_value - self.min_value;
        if span.abs() <= 1.0e-8 {
            return if input >= self.max_value {
                self.end_value
            } else {
                self.start_value
            };
        }
        let alpha = ((input - self.min_value) / span).clamp(0.0, 1.0);
        self.start_value + (self.end_value - self.start_value) * alpha
    }
}

/// Global particle/effect budget scaling settings mirroring `FNiagaraGlobalBudgetScaling`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FNiagaraGlobalBudgetScaling {
    pub b_cull_by_global_budget: bool,
    pub b_scale_max_distance_by_global_budget_use: bool,
    pub b_scale_max_instance_count_by_global_budget_use: bool,
    pub b_scale_system_instance_count_by_global_budget_use: bool,
    pub max_global_budget_usage: f32,
    pub max_distance_scale_by_global_budget_use: FNiagaraLinearRamp,
    pub max_instance_count_scale_by_global_budget_use: FNiagaraLinearRamp,
    pub max_system_instance_count_scale_by_global_budget_use: FNiagaraLinearRamp,
}

impl Default for FNiagaraGlobalBudgetScaling {
    /// Initialize default budget scaling matching `NiagaraEffectType.cpp`.
    fn default() -> Self {
        let default_ramp = FNiagaraLinearRamp::default();
        Self {
            b_cull_by_global_budget: false,
            b_scale_max_distance_by_global_budget_use: false,
            b_scale_max_instance_count_by_global_budget_use: false,
            b_scale_system_instance_count_by_global_budget_use: false,
            max_global_budget_usage: 1.0,
            max_distance_scale_by_global_budget_use: default_ramp,
            max_instance_count_scale_by_global_budget_use: default_ramp,
            max_system_instance_count_scale_by_global_budget_use: default_ramp,
        }
    }
}

/// View-frustum and non-rendered timeout culling settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FNiagaraSystemVisibilityCullingSettings {
    pub b_cull_when_not_rendered: bool,
    pub b_cull_by_view_frustum: bool,
    pub b_allow_pre_culling_by_view_frustum: bool,
    pub max_time_outside_view_frustum: f32,
    pub max_time_without_render: f32,
}

impl Default for FNiagaraSystemVisibilityCullingSettings {
    /// Initialize visibility culling settings matching UE defaults.
    fn default() -> Self {
        Self {
            b_cull_when_not_rendered: false,
            b_cull_by_view_frustum: false,
            b_allow_pre_culling_by_view_frustum: false,
            max_time_outside_view_frustum: 1.0,
            max_time_without_render: 1.0,
        }
    }
}

/// Per-platform scalability thresholds for a `UNiagaraSystem`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FNiagaraSystemScalabilitySettings {
    pub b_active_on_platform: bool,
    pub b_cull_by_distance: bool,
    pub b_cull_max_instance_count: bool,
    pub b_cull_per_system_max_instance_count: bool,
    pub max_distance: f32,
    pub max_instances: i32,
    pub max_system_instances: i32,
    pub visibility_culling: FNiagaraSystemVisibilityCullingSettings,
    pub budget_scaling: FNiagaraGlobalBudgetScaling,
    pub cull_proxy_mode: ENiagaraCullProxyMode,
    pub max_system_proxies: i32,
}

impl Default for FNiagaraSystemScalabilitySettings {
    /// Initialize cleared system scalability settings.
    fn default() -> Self {
        Self {
            b_active_on_platform: true,
            b_cull_by_distance: false,
            b_cull_max_instance_count: false,
            b_cull_per_system_max_instance_count: false,
            max_distance: 0.0,
            max_instances: 0,
            max_system_instances: 0,
            visibility_culling: FNiagaraSystemVisibilityCullingSettings::default(),
            budget_scaling: FNiagaraGlobalBudgetScaling::default(),
            cull_proxy_mode: ENiagaraCullProxyMode::None,
            max_system_proxies: 32,
        }
    }
}

/// Per-platform emitter scalability settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FNiagaraEmitterScalabilitySettings {
    pub b_active_on_platform: bool,
    pub spawn_count_scale: f32,
    pub b_scale_spawn_count: bool,
}

impl Default for FNiagaraEmitterScalabilitySettings {
    /// Initialize emitter scalability with unity spawn scale.
    fn default() -> Self {
        Self {
            b_active_on_platform: true,
            spawn_count_scale: 1.0,
            b_scale_spawn_count: false,
        }
    }
}

/// Per-instance scalability evaluation state tracked by the manager.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNiagaraScalabilityState {
    pub significance: f32,
    pub system_data_index: usize,
    pub b_culled: bool,
    pub b_previous_culled: bool,
    pub b_culled_by_distance: bool,
    pub b_culled_by_instance_count: bool,
    pub b_culled_by_visibility: bool,
    pub b_culled_by_global_budget: bool,
    pub b_dirty: bool,
}

impl FNiagaraScalabilityState {
    /// Return whether culling flags changed or await application.
    pub fn is_dirty(&self) -> bool {
        self.b_dirty || self.b_culled != self.b_previous_culled
    }
}

/// Shared scalability flags per effect/system type.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraScalabilitySystemData {
    pub b_needs_significance_for_active_or_dirty: bool,
    pub b_needs_significance_for_culled: bool,
}

/// Per-instance runtime inputs passed into significance handlers.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNiagaraScalabilityManagedEntry {
    pub lod_distance: f32,
    pub preview_lod_distance: Option<f32>,
    pub age: f32,
    pub time_outside_view_frustum: f32,
    pub time_without_render: f32,
    pub system_instance_count: i32,
    pub is_local_player_owned: bool,
}

/// Built-in significance scoring policy mirroring `UNiagaraSignificanceHandler` subclasses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraSignificanceHandler {
    #[default]
    None,
    Distance,
    Age,
}

impl ENiagaraSignificanceHandler {
    /// Score active or dirty instances into `out_indices` following UE significance handlers.
    pub fn calculate_significance(
        self,
        entries: &[FNiagaraScalabilityManagedEntry],
        out_state: &mut [FNiagaraScalabilityState],
        system_data: &[FNiagaraScalabilitySystemData],
        out_indices: &mut Vec<usize>,
    ) {
        out_indices.clear();
        for (idx, (entry, state)) in entries.iter().zip(out_state.iter_mut()).enumerate() {
            let sys_data = system_data
                .get(state.system_data_index)
                .copied()
                .unwrap_or_default();
            let add_index = (sys_data.b_needs_significance_for_active_or_dirty
                && (!state.b_culled || state.is_dirty()))
                || sys_data.b_needs_significance_for_culled;
            match self {
                Self::Distance => {
                    if state.b_culled && !sys_data.b_needs_significance_for_culled {
                        state.significance = 0.0;
                    } else {
                        let lod_dist = entry.preview_lod_distance.unwrap_or(entry.lod_distance);
                        state.significance = if lod_dist > 0.0 { 1.0 / lod_dist } else { 0.0 };
                    }
                    if add_index {
                        out_indices.push(idx);
                    }
                }
                Self::Age => {
                    if state.b_culled {
                        state.significance = 0.0;
                    } else {
                        state.significance = if entry.age > 0.0 {
                            1.0 / entry.age
                        } else {
                            0.0
                        };
                    }
                    if add_index {
                        out_indices.push(idx);
                    }
                }
                Self::None => {}
            }
        }
    }
}

/// Selective per-platform override for system scalability settings matching `FNiagaraSystemScalabilityOverride`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNiagaraSystemScalabilityOverride {
    pub platforms: FNiagaraPlatformSet,
    pub b_override_distance_settings: bool,
    pub b_cull_by_distance: bool,
    pub max_distance: f32,
    pub b_override_instance_count_settings: bool,
    pub b_cull_max_instance_count: bool,
    pub max_instances: i32,
    pub b_override_per_system_instance_count_settings: bool,
    pub b_cull_per_system_max_instance_count: bool,
    pub max_system_instances: i32,
}
/// Shared scalability and budget classification asset matching `UNiagaraEffectType`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UNiagaraEffectType {
    pub b_allow_culling_for_local_players: bool,
    pub update_frequency: ENiagaraScalabilityUpdateFrequency,
    pub cull_reaction: ENiagaraCullReaction,
    pub significance_handler: ENiagaraSignificanceHandler,
    pub system_scalability_settings: Vec<FNiagaraSystemScalabilitySettings>,
    pub emitter_scalability_settings: Vec<FNiagaraEmitterScalabilitySettings>,
    pub platform_system_entries: Vec<(FNiagaraPlatformSet, FNiagaraSystemScalabilitySettings)>,
    pub platform_emitter_entries: Vec<(FNiagaraPlatformSet, FNiagaraEmitterScalabilitySettings)>,
    pub num_instances: i32,
    pub b_new_systems_since_last_scalability_update: bool,
}

impl UNiagaraEffectType {
    /// Return the first active platform system scalability settings or neutral defaults.
    pub fn get_active_system_scalability_settings(&self) -> FNiagaraSystemScalabilitySettings {
        if let Some((_, settings)) = self
            .platform_system_entries
            .iter()
            .find(|(p, _)| p.is_active())
        {
            return *settings;
        }
        self.system_scalability_settings
            .iter()
            .copied()
            .find(|settings| settings.b_active_on_platform)
            .unwrap_or_default()
    }

    /// Return the first active platform emitter scalability settings or neutral defaults.
    pub fn get_active_emitter_scalability_settings(&self) -> FNiagaraEmitterScalabilitySettings {
        if let Some((_, settings)) = self
            .platform_emitter_entries
            .iter()
            .find(|(p, _)| p.is_active())
        {
            return *settings;
        }
        self.emitter_scalability_settings
            .iter()
            .copied()
            .find(|settings| settings.b_active_on_platform)
            .unwrap_or_default()
    }

    /// Resolve active system scalability settings and apply the first active override.
    pub fn resolve_system_scalability_with_overrides(
        &self,
        overrides: &[FNiagaraSystemScalabilityOverride],
    ) -> FNiagaraSystemScalabilitySettings {
        let mut resolved = self.get_active_system_scalability_settings();
        if let Some(ov) = overrides.iter().find(|o| o.platforms.is_active()) {
            if ov.b_override_distance_settings {
                resolved.b_cull_by_distance = ov.b_cull_by_distance;
                resolved.max_distance = ov.max_distance;
            }
            if ov.b_override_instance_count_settings {
                resolved.b_cull_max_instance_count = ov.b_cull_max_instance_count;
                resolved.max_instances = ov.max_instances;
            }
            if ov.b_override_per_system_instance_count_settings {
                resolved.b_cull_per_system_max_instance_count =
                    ov.b_cull_per_system_max_instance_count;
                resolved.max_system_instances = ov.max_system_instances;
            }
        }
        resolved
    }
    /// Evaluate distance, budget, and visibility culling for one managed instance.
    pub fn evaluate_culling(
        &self,
        entry: &FNiagaraScalabilityManagedEntry,
        total_effect_instances: i32,
        global_budget_use: f32,
    ) -> FNiagaraScalabilityState {
        let mut state = FNiagaraScalabilityState::default();
        if entry.is_local_player_owned && !self.b_allow_culling_for_local_players {
            return state;
        }
        let settings = self.get_active_system_scalability_settings();
        if settings.budget_scaling.b_cull_by_global_budget
            && global_budget_use > settings.budget_scaling.max_global_budget_usage
        {
            state.b_culled_by_global_budget = true;
        }
        let dist_scale = if settings
            .budget_scaling
            .b_scale_max_distance_by_global_budget_use
        {
            settings
                .budget_scaling
                .max_distance_scale_by_global_budget_use
                .evaluate(global_budget_use)
        } else {
            1.0
        };
        if settings.b_cull_by_distance && entry.lod_distance > settings.max_distance * dist_scale {
            state.b_culled_by_distance = true;
        }
        if settings.visibility_culling.b_cull_when_not_rendered
            && entry.time_without_render > settings.visibility_culling.max_time_without_render
        {
            state.b_culled_by_visibility = true;
        }
        if settings.visibility_culling.b_cull_by_view_frustum
            && entry.time_outside_view_frustum
                > settings.visibility_culling.max_time_outside_view_frustum
        {
            state.b_culled_by_visibility = true;
        }
        let max_effect_scale = if settings
            .budget_scaling
            .b_scale_max_instance_count_by_global_budget_use
        {
            settings
                .budget_scaling
                .max_instance_count_scale_by_global_budget_use
                .evaluate(global_budget_use)
        } else {
            1.0
        };
        let eff_max_instances = ((settings.max_instances as f32) * max_effect_scale).floor() as i32;
        if settings.b_cull_max_instance_count && total_effect_instances > eff_max_instances {
            state.b_culled_by_instance_count = true;
        }
        if settings.b_cull_per_system_max_instance_count
            && entry.system_instance_count > settings.max_system_instances
        {
            state.b_culled_by_instance_count = true;
        }
        state.b_culled = state.b_culled_by_distance
            || state.b_culled_by_instance_count
            || state.b_culled_by_visibility
            || state.b_culled_by_global_budget;
        state
    }
}
