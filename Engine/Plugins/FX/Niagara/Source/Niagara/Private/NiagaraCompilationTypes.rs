use crate::niagara_script::ENiagaraScriptCompileStatus;
use crate::niagara_system_render_data::ENiagaraFeatureLevel;
use hashbrown::{HashMap, HashSet};

/// Compile event severity matching UE `ENiagaraCompileEventSeverity`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraCompileEventSeverity {
    #[default]
    Log,
    Display,
    Warning,
    Error,
}

/// Compile diagnostic event matching UE `FNiagaraCompileEvent`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraCompileEvent {
    pub severity: ENiagaraCompileEventSeverity,
    pub message: String,
}

impl FNiagaraCompileEvent {
    /// Construct a compile event with severity and message.
    pub fn new(severity: ENiagaraCompileEventSeverity, message: impl Into<String>) -> Self {
        Self {
            severity,
            message: message.into(),
        }
    }
}

/// Canonical HLSLcc VM shader format name matching `NiagaraCompilation::VMFormatHLSLcc`.
pub const VM_FORMAT_HLSLCC: &str = "VVM_1_0";
/// Canonical DXC/SPIR-V VM shader format name matching `NiagaraCompilation::VMFormatDXC`.
pub const VM_FORMAT_DXC: &str = "VVM_DXC";

/// Determine whether the DXC VM compiler path is active matching `NiagaraCompilation::UseVVMDXCPath`.
pub fn use_vvm_dxc_path(cvar_override: i32, project_setting_use_dxc: bool) -> bool {
    if cvar_override != 0 {
        return cvar_override > 0;
    }
    project_setting_use_dxc
}

/// Return active VM shader format name matching `NiagaraCompilation::GetVMShaderFormatName`.
pub fn get_vm_shader_format_name(
    cvar_override: i32,
    project_setting_use_dxc: bool,
) -> &'static str {
    if use_vvm_dxc_path(cvar_override, project_setting_use_dxc) {
        VM_FORMAT_DXC
    } else {
        VM_FORMAT_HLSLCC
    }
}

/// Compilation mode matching `ENiagaraCompilationMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraCompilationMode {
    #[default]
    Original,
    AsyncTasks,
}

/// Per-script compilation timing breakdown matching `FNiagaraScriptCompileMetrics`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNiagaraScriptCompileMetrics {
    pub task_wall_time: f32,
    pub ddc_fetch_time: f32,
    pub compiler_wall_time: f32,
    pub compiler_worker_time: f32,
    pub compiler_preprocess_time: f32,
    pub translate_time: f32,
    pub byte_code_optimize_time: f32,
}

/// System-wide compilation timing metrics matching `FNiagaraSystemCompileMetrics`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraSystemCompileMetrics {
    pub system_compile_wall_time: f32,
    pub system_precompile_time: f32,
    pub system_compilation_copy_time: f32,
    pub script_metrics: HashMap<String, FNiagaraScriptCompileMetrics>,
}

/// Compiled GPU shader record matching `FNiagaraCompiledShaderInfo`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraCompiledShaderInfo {
    pub shader_hash: u64,
    pub compilation_errors: Vec<String>,
    pub target_platform: String,
    pub shader_platform: String,
    pub feature_level: ENiagaraFeatureLevel,
}

/// Compiled VM executable data subset validated and applied by `FNiagaraActiveCompilationAsyncTask`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraCompiledExeData {
    pub attributes: Vec<String>,
    pub last_compile_status: ENiagaraScriptCompileStatus,
    pub last_compile_events: Vec<FNiagaraCompileEvent>,
}

/// Per-script async compile payload matching `FNiagaraScriptAsyncCompileData`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraScriptAsyncCompileData {
    pub compile_id: u64,
    pub source_compile_id: u64,
    pub exe_data: Option<FNiagaraCompiledExeData>,
    pub compiled_shaders: Vec<FNiagaraCompiledShaderInfo>,
    pub unique_emitter_name: String,
    pub emitter_id: i32,
    pub compile_metrics: FNiagaraScriptCompileMetrics,
    pub from_derived_data_cache: bool,
    pub rapid_iteration_parameters: Vec<String>,
}

/// Aggregated system async compile results matching `FNiagaraSystemAsyncCompileResults`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraSystemAsyncCompileResults {
    pub compilation_task: i32,
    pub compile_result_map: HashMap<String, FNiagaraScriptAsyncCompileData>,
    pub exposed_variables: Vec<String>,
    pub forced: bool,
    pub combined_compile_time: f32,
    pub start_time: f32,
}

/// Map of target script states passed to `FNiagaraActiveCompilationAsyncTask::apply`.
pub type FTargetScriptStateMap = HashMap<String, FNiagaraTargetScriptState>;

/// Target script state mutated during `FNiagaraActiveCompilationAsyncTask::Apply`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraTargetScriptState {
    pub script_name: String,
    pub current_compile_id: u64,
    pub applied_compile_id: u64,
    pub applied_ri_params: Vec<String>,
    pub applied_shaders: Vec<FNiagaraCompiledShaderInfo>,
    pub applied_attributes: Vec<String>,
    pub post_ri_compile_id: u64,
}

/// Query options matching `FNiagaraQueryCompilationOptions`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FNiagaraQueryCompilationOptions {
    pub max_wait_duration: f64,
    pub wait: bool,
    pub generate_timings_file: bool,
}

impl Default for FNiagaraQueryCompilationOptions {
    /// Construct default query options with `MaxWaitDuration = 0.125`.
    fn default() -> Self {
        Self {
            max_wait_duration: 0.125,
            wait: false,
            generate_timings_file: false,
        }
    }
}

/// Active async compilation controller matching `FNiagaraActiveCompilationAsyncTask`.
#[derive(Clone, Debug)]
pub struct FNiagaraActiveCompilationAsyncTask {
    pub compile_request_handle: i32,
    pub compile_results: FNiagaraSystemAsyncCompileResults,
    pub task_start_time: f64,
    pub forced: bool,
    pub should_apply: bool,
}

impl Default for FNiagaraActiveCompilationAsyncTask {
    /// Construct an idle async compilation task handle.
    fn default() -> Self {
        Self {
            compile_request_handle: -1,
            compile_results: FNiagaraSystemAsyncCompileResults::default(),
            task_start_time: 0.0,
            forced: false,
            should_apply: true,
        }
    }
}

impl FNiagaraActiveCompilationAsyncTask {
    /// Mark this compilation task as invalidated so results are not applied matching `Invalidate`.
    pub fn invalidate(&mut self) {
        self.should_apply = false;
    }

    /// Return whether results should be applied matching `ShouldApply`.
    pub fn should_apply(&self) -> bool {
        self.should_apply
    }

    /// Return whether this compile was forced matching `WasForced`.
    pub fn was_forced(&self) -> bool {
        self.forced
    }

    /// Return false matching `FNiagaraActiveCompilationAsyncTask::BlocksGarbageCollection`.
    pub fn blocks_garbage_collection(&self) -> bool {
        false
    }

    /// Validate that System Spawn and System Update attributes match (`ValidateConsistentResults`).
    pub fn validate_consistent_results(
        &mut self,
        system_spawn_script: &str,
        system_update_script: &str,
    ) -> bool {
        let spawn_valid = self
            .compile_results
            .compile_result_map
            .get(system_spawn_script)
            .and_then(|r| r.exe_data.as_ref())
            .is_some_and(|e| e.last_compile_status != ENiagaraScriptCompileStatus::Error);
        let update_valid = self
            .compile_results
            .compile_result_map
            .get(system_update_script)
            .and_then(|r| r.exe_data.as_ref())
            .is_some_and(|e| e.last_compile_status != ENiagaraScriptCompileStatus::Error);

        if !(spawn_valid && update_valid) {
            return true;
        }

        let spawn_attrs = self.compile_results.compile_result_map[system_spawn_script]
            .exe_data
            .as_ref()
            .map(|e| e.attributes.clone())
            .unwrap_or_default();
        let update_attrs = self.compile_results.compile_result_map[system_update_script]
            .exe_data
            .as_ref()
            .map(|e| e.attributes.clone())
            .unwrap_or_default();

        if spawn_attrs == update_attrs {
            return true;
        }

        if self.forced {
            let missing: Vec<&str> = spawn_attrs
                .iter()
                .filter(|a| !update_attrs.contains(*a))
                .map(String::as_str)
                .collect();
            let additional: Vec<&str> = update_attrs
                .iter()
                .filter(|a| !spawn_attrs.contains(*a))
                .map(String::as_str)
                .collect();
            let msg = format!(
                "System Spawn/Update scripts have attributes which don't match!\n\tMissing update attributes: {}\n\tAdditional update attributes: {}",
                missing.join(", "),
                additional.join(", ")
            );
            if let Some(spawn_req) = self
                .compile_results
                .compile_result_map
                .get_mut(system_spawn_script)
                && let Some(exe) = spawn_req.exe_data.as_mut()
            {
                exe.last_compile_status = ENiagaraScriptCompileStatus::Error;
                exe.last_compile_events.push(FNiagaraCompileEvent::new(
                    ENiagaraCompileEventSeverity::Error,
                    msg,
                ));
            }
        }
        false
    }

    /// Apply compiled scripts and exposed variables in two passes matching `Apply`.
    pub fn apply(
        &self,
        target_scripts: &mut HashMap<String, FNiagaraTargetScriptState>,
        exposed_parameters: &mut Vec<String>,
        is_running_cook_commandlet: bool,
    ) {
        let mut edited_during_compile: HashSet<String> = HashSet::new();
        for (name, res) in &self.compile_results.compile_result_map {
            if let Some(script) = target_scripts.get(name)
                && script.current_compile_id != res.source_compile_id
            {
                edited_during_compile.insert(name.clone());
            }
        }

        // Pass 1: apply rapid iteration parameters without removing disabled parameters.
        for (name, res) in &self.compile_results.compile_result_map {
            if let Some(script) = target_scripts.get_mut(name) {
                for param in &res.rapid_iteration_parameters {
                    if !script.applied_ri_params.contains(param) {
                        script.applied_ri_params.push(param.clone());
                    }
                }
            }
        }

        // Pass 2: apply VM results and shaders, keeping SourceCompileId for scripts edited in flight.
        for (name, res) in &self.compile_results.compile_result_map {
            if let Some(script) = target_scripts.get_mut(name)
                && let Some(exe) = &res.exe_data
            {
                let updated_id = if edited_during_compile.contains(name) {
                    res.source_compile_id
                } else {
                    script.post_ri_compile_id
                };
                script.applied_compile_id = updated_id;
                script.applied_attributes = exe.attributes.clone();
                if !res.compiled_shaders.is_empty() {
                    script.applied_shaders = res.compiled_shaders.clone();
                }
            }
        }

        if !is_running_cook_commandlet {
            for var in &self.compile_results.exposed_variables {
                if !exposed_parameters.contains(var) {
                    exposed_parameters.push(var.clone());
                }
            }
        }
    }

    /// Format sorted CSV timing report matching `FNiagaraActiveCompilation::WriteTimingsEntry`.
    pub fn format_timings_entry(
        system_name: &str,
        timings_source: &str,
        metrics: &FNiagaraSystemCompileMetrics,
    ) -> String {
        let mut sorted: Vec<&String> = metrics.script_metrics.keys().collect();
        sorted.sort();
        let mut out = format!(
            "==  Compiling {system_name} using {timings_source}\n== Task count: {} -> {:.6}s for full task\n",
            sorted.len(),
            metrics.system_compile_wall_time
        );
        if !sorted.is_empty() {
            out.push_str("Script, Task Wall Time, DDC Fetch, Translate, Compile (Wall Time), Compile (Preprocess), Compile (Worker), Byte Code Optimize\n");
            for key in sorted {
                let m = &metrics.script_metrics[key];
                out.push_str(&format!(
                    "{key}, {:.6}, {:.6}, {:.6}, {:.6}, {:.6}, {:.6}, {:.6}\n",
                    m.task_wall_time,
                    m.ddc_fetch_time,
                    m.translate_time,
                    m.compiler_wall_time,
                    m.compiler_preprocess_time,
                    m.compiler_worker_time,
                    m.byte_code_optimize_time
                ));
            }
        }
        out
    }
}
