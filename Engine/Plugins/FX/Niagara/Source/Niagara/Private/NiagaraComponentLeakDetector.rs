use hashbrown::HashMap;

/// Leak reporting timing mode matching `NiagaraComponentLeakDetectorPrivate::EReportLeakType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EReportLeakType {
    Never = 0,
    #[default]
    Immediate = 1,
    PostGC = 2,
}

/// CVar-backed leak detector configuration matching UE `NiagaraComponentLeakDetectorPrivate`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FLeakDetectorConfig {
    pub enabled: bool,
    pub tick_delta_seconds: f64,
    pub growth_count_threshold: i32,
    pub report_active_leaks: EReportLeakType,
    pub report_total_leaks: EReportLeakType,
    pub report_scalability_issues: EReportLeakType,
    pub gc_report_enabled: bool,
}

impl Default for FLeakDetectorConfig {
    /// Construct UE 6 default leak detector CVar values.
    fn default() -> Self {
        Self {
            enabled: false,
            tick_delta_seconds: 1.0,
            growth_count_threshold: 16,
            report_active_leaks: EReportLeakType::Immediate,
            report_total_leaks: EReportLeakType::PostGC,
            report_scalability_issues: EReportLeakType::Immediate,
            gc_report_enabled: true,
        }
    }
}

/// Live component snapshot scanned during `FNiagaraComponentLeakDetector::Tick`.
#[derive(Clone, Debug)]
pub struct FLeakDetectorComponentSample {
    pub system_name: String,
    pub in_target_world: bool,
    pub free_in_pool: bool,
    pub is_active: bool,
    pub is_execution_active: bool,
    pub max_system_instances_limit: i32,
}

/// Per-system leak counters matching `FNiagaraComponentLeakDetector::FSystemData`.
#[derive(Clone, Debug, Default)]
pub struct FLeakDetectorSystemData {
    pub total_curr_count: i32,
    pub total_prev_count: i32,
    pub total_growth_counter: i32,
    pub total_shrink_counter: i32,
    pub total_has_warned: bool,
    pub total_false_warning: bool,
    pub active_curr_count: i32,
    pub active_prev_count: i32,
    pub active_growth_counter: i32,
    pub active_shrink_counter: i32,
    pub active_has_warned: bool,
    pub active_false_warning: bool,
    pub scalability_allowed_active: i32,
    pub scalability_curr_active: i32,
    pub scalability_max_active: i32,
    pub scalability_has_warned: bool,
}

/// Component leak and scalability overrun detector matching UE `FNiagaraComponentLeakDetector`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraComponentLeakDetector {
    pub config: FLeakDetectorConfig,
    pub next_update_time: f64,
    pub per_system_data: HashMap<String, FLeakDetectorSystemData>,
    pub warnings: Vec<(String, String)>,
}

impl FNiagaraComponentLeakDetector {
    /// Sample world components when `current_time >= next_update_time` matching `Tick`.
    pub fn tick(&mut self, current_time: f64, components: &[FLeakDetectorComponentSample]) {
        if !self.config.enabled || current_time < self.next_update_time {
            return;
        }
        self.next_update_time = current_time + self.config.tick_delta_seconds;

        for comp in components {
            if !comp.in_target_world || comp.free_in_pool || comp.system_name.is_empty() {
                continue;
            }
            let data = self
                .per_system_data
                .entry(comp.system_name.clone())
                .or_insert_with(|| FLeakDetectorSystemData {
                    scalability_allowed_active: comp.max_system_instances_limit,
                    ..Default::default()
                });
            data.total_curr_count += 1;
            if comp.is_active {
                data.active_curr_count += 1;
                if comp.is_execution_active {
                    data.scalability_curr_active += 1;
                }
            }
        }

        let cfg = self.config;
        let warnings = &mut self.warnings;
        for (sys_name, data) in &mut self.per_system_data {
            if data.total_curr_count > data.total_prev_count {
                data.total_growth_counter += 1;
            } else if data.total_curr_count < data.total_prev_count {
                data.total_shrink_counter += 1;
            }
            data.total_prev_count = data.total_curr_count;
            data.total_curr_count = 0;

            if data.active_curr_count > data.active_prev_count {
                data.active_growth_counter += 1;
            } else if data.active_curr_count < data.active_prev_count {
                data.active_shrink_counter += 1;
            }
            data.active_prev_count = data.active_curr_count;
            data.active_curr_count = 0;

            data.scalability_max_active = data
                .scalability_max_active
                .max(data.scalability_curr_active);
            data.scalability_curr_active = 0;

            report_leak(EReportLeakType::Immediate, &cfg, sys_name, data, warnings);
        }
    }

    /// Emit Post-GC leak diagnostics matching `FNiagaraComponentLeakDetector::ReportLeaks`.
    pub fn report_leaks(&mut self) {
        if !self.config.enabled || !self.config.gc_report_enabled {
            return;
        }
        let cfg = self.config;
        let warnings = &mut self.warnings;
        for (sys_name, data) in &mut self.per_system_data {
            report_leak(EReportLeakType::PostGC, &cfg, sys_name, data, warnings);
        }
    }
}

/// Evaluate leak/false-positive/scalability thresholds matching `NiagaraComponentLeakDetectorPrivate::ReportLeak`.
fn report_leak(
    phase: EReportLeakType,
    cfg: &FLeakDetectorConfig,
    sys_name: &str,
    data: &mut FLeakDetectorSystemData,
    warnings: &mut Vec<(String, String)>,
) {
    if phase == cfg.report_total_leaks {
        if !data.total_has_warned {
            if data.total_shrink_counter == 0
                && data.total_growth_counter >= cfg.growth_count_threshold
            {
                data.total_has_warned = true;
                warnings.push((
                    sys_name.to_string(),
                    format!(
                        "Potential component leak System({sys_name}) (Total:{}), please investigate.",
                        data.total_prev_count
                    ),
                ));
            }
        } else if !data.total_false_warning && data.total_shrink_counter > 0 {
            data.total_false_warning = true;
            warnings.push((
                sys_name.to_string(),
                format!(
                    "Potential invalid component leak reported for System({sys_name}) (Total:{}).",
                    data.total_prev_count
                ),
            ));
        }
    }

    if phase == cfg.report_active_leaks {
        if !data.active_has_warned {
            if data.active_shrink_counter == 0
                && data.active_growth_counter >= cfg.growth_count_threshold
            {
                data.active_has_warned = true;
                warnings.push((
                    sys_name.to_string(),
                    format!(
                        "Potential Active Component leak System({sys_name}) (Active:{}), please investigate.",
                        data.active_prev_count
                    ),
                ));
            }
        } else if !data.active_false_warning && data.active_shrink_counter > 0 {
            data.active_false_warning = true;
            warnings.push((
                sys_name.to_string(),
                format!(
                    "Potential invalid active component leak reported for System({sys_name}) (Active: {}).",
                    data.active_prev_count
                ),
            ));
        }
    }

    if phase == cfg.report_scalability_issues
        && !data.scalability_has_warned
        && data.scalability_allowed_active > 0
        && data.scalability_max_active > data.scalability_allowed_active
    {
        data.scalability_has_warned = true;
        warnings.push((
            sys_name.to_string(),
            format!(
                "Scalability instance count limit blown for System({sys_name}) (Active: {}) (Limit: {}).",
                data.scalability_max_active, data.scalability_allowed_active
            ),
        ));
    }
}
