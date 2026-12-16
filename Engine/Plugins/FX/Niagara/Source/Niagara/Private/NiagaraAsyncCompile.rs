use hashbrown::HashMap;

use crate::niagara_data_interface_rw::INDEX_NONE_U32;
use crate::niagara_script::{
    ENiagaraScriptCompileStatus, FNiagaraVMExecutableData, FNiagaraVMExecutableDataId,
    UNiagaraScript,
};

/// Derived-data cache map keyed by Niagara compile key string.
pub type FNiagaraDdcStore = HashMap<String, FNiagaraVMExecutableData>;

/// State machine stages for async Niagara script compilation (`ENiagaraCompilationState`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENiagaraCompilationState {
    #[default]
    CheckDDC,
    Precompile,
    StartCompileJob,
    AwaitResult,
    OptimizeByteCode,
    ProcessResult,
    PutToDDC,
    Finished,
    Aborted,
}

/// Pair associating an emitter/script target with its pending compile output.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FEmitterCompiledScriptPair {
    pub b_results_ready: bool,
    pub emitter_name: String,
    pub script_name: String,
    pub pending_job_id: u32,
    pub compile_id: FNiagaraVMExecutableDataId,
    pub compile_results: Option<FNiagaraVMExecutableData>,
    pub compile_time_ms: u32,
}

/// Compilation timing metrics captured per `FNiagaraAsyncCompileTask`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNiagaraScriptCompileMetrics {
    pub hlsl_copy_time: f32,
    pub hlsl_compile_time: f32,
    pub bytecode_optimize_time: f32,
    pub b_loaded_from_ddc: bool,
}

/// Asynchronous Niagara script compilation task matching UE `FNiagaraAsyncCompileTask`.
#[derive(Clone, Debug)]
pub struct FNiagaraAsyncCompileTask {
    pub ddc_key: String,
    pub asset_path: String,
    pub unique_emitter_name: String,
    pub b_compilable_script: bool,
    pub b_results_from_ddc: bool,
    pub b_check_ddc_enabled: bool,
    pub script_pair: FEmitterCompiledScriptPair,
    pub compile_metrics: FNiagaraScriptCompileMetrics,
    pub current_state: ENiagaraCompilationState,
    pub exe_data: Option<FNiagaraVMExecutableData>,
    pub raw_bytecode_input: Vec<u8>,
}

impl FNiagaraAsyncCompileTask {
    /// Construct a new async compilation task starting at `CheckDDC` (or `Precompile`).
    pub fn new(
        asset_path: impl Into<String>,
        script_pair: FEmitterCompiledScriptPair,
        b_compilable_script: bool,
        b_check_ddc_enabled: bool,
    ) -> Self {
        let ddc_key = script_pair.compile_id.to_key_string();
        let initial_state = if b_check_ddc_enabled {
            ENiagaraCompilationState::CheckDDC
        } else {
            ENiagaraCompilationState::Precompile
        };
        Self {
            ddc_key,
            asset_path: asset_path.into(),
            unique_emitter_name: script_pair.emitter_name.clone(),
            b_compilable_script,
            b_results_from_ddc: false,
            b_check_ddc_enabled,
            script_pair,
            compile_metrics: FNiagaraScriptCompileMetrics::default(),
            current_state: initial_state,
            exe_data: None,
            raw_bytecode_input: Vec::new(),
        }
    }

    /// Return true when this task has reached `Finished` or `Aborted`.
    pub fn is_done(&self) -> bool {
        matches!(
            self.current_state,
            ENiagaraCompilationState::Finished | ENiagaraCompilationState::Aborted
        )
    }

    /// Transition the task to `new_state`.
    pub fn move_to_state(&mut self, new_state: ENiagaraCompilationState) {
        self.current_state = new_state;
    }

    /// Abort the compilation task immediately and mark results unready.
    pub fn abort_task(&mut self) {
        self.script_pair.b_results_ready = false;
        self.script_pair.pending_job_id = INDEX_NONE_U32;
        self.move_to_state(ENiagaraCompilationState::Aborted);
    }

    /// Advance the compilation task by one state transition using `ddc_store`.
    pub fn process_current_state(
        &mut self,
        ddc_store: &mut HashMap<String, FNiagaraVMExecutableData>,
    ) {
        match self.current_state {
            ENiagaraCompilationState::CheckDDC => {
                if !self.b_compilable_script {
                    self.process_non_compilable_script();
                    return;
                }
                if let Some(cached) = ddc_store.get(&self.ddc_key).cloned() {
                    self.b_results_from_ddc = true;
                    self.compile_metrics.b_loaded_from_ddc = true;
                    self.exe_data = Some(cached);
                    self.move_to_state(ENiagaraCompilationState::ProcessResult);
                } else {
                    self.move_to_state(ENiagaraCompilationState::Precompile);
                }
            }
            ENiagaraCompilationState::Precompile => {
                if !self.b_compilable_script {
                    self.process_non_compilable_script();
                    return;
                }
                self.move_to_state(ENiagaraCompilationState::StartCompileJob);
            }
            ENiagaraCompilationState::StartCompileJob => {
                self.script_pair.pending_job_id = 1;
                self.move_to_state(ENiagaraCompilationState::AwaitResult);
            }
            ENiagaraCompilationState::AwaitResult => {
                let mut exe = FNiagaraVMExecutableData::default();
                exe.byte_code.set_data(self.raw_bytecode_input.clone());
                exe.last_compile_status = if self.raw_bytecode_input.is_empty() {
                    ENiagaraScriptCompileStatus::Error
                } else {
                    ENiagaraScriptCompileStatus::UpToDate
                };
                exe.last_op_count = self.raw_bytecode_input.len() as u32;
                self.exe_data = Some(exe);
                self.script_pair.pending_job_id = INDEX_NONE_U32;
                self.move_to_state(ENiagaraCompilationState::OptimizeByteCode);
            }
            ENiagaraCompilationState::OptimizeByteCode => {
                if let Some(exe) = self.exe_data.as_mut() {
                    exe.optimized_byte_code = exe.byte_code.clone();
                    let _ = exe.optimized_byte_code.compress();
                }
                self.move_to_state(ENiagaraCompilationState::ProcessResult);
            }
            ENiagaraCompilationState::ProcessResult => {
                self.script_pair.compile_results = self.exe_data.clone();
                self.script_pair.b_results_ready = true;
                if self.b_results_from_ddc || !self.b_check_ddc_enabled {
                    self.move_to_state(ENiagaraCompilationState::Finished);
                } else {
                    self.move_to_state(ENiagaraCompilationState::PutToDDC);
                }
            }
            ENiagaraCompilationState::PutToDDC => {
                if let Some(exe) = self.exe_data.as_ref()
                    && exe.is_valid()
                {
                    ddc_store.insert(self.ddc_key.clone(), exe.clone());
                }
                self.move_to_state(ENiagaraCompilationState::Finished);
            }
            ENiagaraCompilationState::Finished | ENiagaraCompilationState::Aborted => {}
        }
    }

    /// Complete a script that does not require VM bytecode generation.
    fn process_non_compilable_script(&mut self) {
        let exe = FNiagaraVMExecutableData {
            last_compile_status: ENiagaraScriptCompileStatus::Ignored,
            ..FNiagaraVMExecutableData::default()
        };
        self.exe_data = Some(exe.clone());
        self.script_pair.compile_results = Some(exe);
        self.script_pair.b_results_ready = true;
        self.move_to_state(ENiagaraCompilationState::Finished);
    }
}

/// Active multi-script compilation batch matching `FNiagaraActiveCompilationDefault`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraActiveCompilationDefault {
    pub tasks: Vec<FNiagaraAsyncCompileTask>,
    pub b_all_scripts_synchronized: bool,
}

impl FNiagaraActiveCompilationDefault {
    /// Add a script compile task to the active batch.
    pub fn add_task(&mut self, task: FNiagaraAsyncCompileTask) {
        self.tasks.push(task);
    }

    /// Abort all tasks in this compilation batch.
    pub fn abort(&mut self) {
        for task in &mut self.tasks {
            task.abort_task();
        }
    }

    /// Advance all tasks until complete or one step per poll, returning true when all are done.
    pub fn query_compile_complete(
        &mut self,
        ddc_store: &mut HashMap<String, FNiagaraVMExecutableData>,
        b_wait: bool,
    ) -> bool {
        loop {
            let mut all_done = true;
            for task in &mut self.tasks {
                if !task.is_done() {
                    task.process_current_state(ddc_store);
                    if !task.is_done() {
                        all_done = false;
                    }
                }
            }
            if all_done || !b_wait {
                return all_done;
            }
        }
    }

    /// Verify that every finished task produced consistent ready results.
    pub fn validate_consistent_results(&self) -> bool {
        !self.tasks.is_empty()
            && self.tasks.iter().all(|t| {
                t.current_state == ENiagaraCompilationState::Finished
                    && t.script_pair.b_results_ready
            })
    }

    /// Apply compiled executable data onto matching `UNiagaraScript` targets.
    pub fn apply(&mut self, scripts: &mut [UNiagaraScript]) -> usize {
        let mut applied = 0usize;
        for task in &self.tasks {
            if task.current_state != ENiagaraCompilationState::Finished {
                continue;
            }
            let Some(exe) = task.script_pair.compile_results.as_ref() else {
                continue;
            };
            if let Some(target) = scripts
                .iter_mut()
                .find(|s| s.name == task.script_pair.script_name)
            {
                target.vm_executable_data_id = task.script_pair.compile_id.clone();
                target.vm_executable_data = exe.clone();
                applied += 1;
            }
        }
        self.b_all_scripts_synchronized = true;
        applied
    }
}
