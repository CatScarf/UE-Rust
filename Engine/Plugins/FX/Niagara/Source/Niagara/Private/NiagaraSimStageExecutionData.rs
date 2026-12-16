/// Editor loop range configuration matching `FNiagaraSimStageExecutionLoopEditorData`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraSimStageExecutionLoopEditorData {
    pub enabled: bool,
    pub num_loops_binding_name: String,
    pub num_loops: i32,
    pub stage_name_start: String,
    pub stage_name_end: String,
}

/// Compiled runtime simulation stage execution loop matching `FNiagaraSimStageExecutionLoopData`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraSimStageExecutionLoopData {
    pub num_loops_binding: String,
    pub num_loops: i32,
    pub start_stage_index: usize,
    pub end_stage_index: usize,
}

/// Compiled simulation stage execution loop schedule matching `FNiagaraSimStageExecutionData`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraSimStageExecutionData {
    pub stage_names: Vec<String>,
    pub execution_loops: Vec<FNiagaraSimStageExecutionLoopData>,
}

impl FNiagaraSimStageExecutionData {
    /// Build linear and looped stage ranges, falling back to linear on invalid/overlapping loops (`Build`).
    pub fn build(
        &mut self,
        in_stage_names: &[String],
        editor_loops: &[FNiagaraSimStageExecutionLoopEditorData],
    ) -> bool {
        self.execution_loops.clear();
        self.stage_names = in_stage_names.to_vec();
        if self.stage_names.is_empty() {
            return true;
        }

        let num_stages = self.stage_names.len();
        let mut per_stage_loop: Vec<Option<usize>> = vec![None; num_stages];
        let mut loops_valid = true;

        for (loop_idx, loop_data) in editor_loops.iter().enumerate() {
            if !loop_data.enabled
                || loop_data.stage_name_start.is_empty()
                || loop_data.stage_name_end.is_empty()
            {
                continue;
            }
            let start_idx = self
                .stage_names
                .iter()
                .position(|n| n == &loop_data.stage_name_start);
            let end_idx = self
                .stage_names
                .iter()
                .position(|n| n == &loop_data.stage_name_end);
            let (Some(start), Some(end)) = (start_idx, end_idx) else {
                loops_valid = false;
                break;
            };
            if end < start {
                loops_valid = false;
                break;
            }
            for slot in per_stage_loop.iter_mut().take(end + 1).skip(start) {
                if slot.is_some() {
                    loops_valid = false;
                }
                *slot = Some(loop_idx);
            }
        }

        if !loops_valid {
            per_stage_loop.fill(None);
        }

        // Stage 0 always starts the initial linear loop matching UE `FNiagaraSimStageExecutionData::Build`.
        let mut current = FNiagaraSimStageExecutionLoopData {
            num_loops_binding: String::new(),
            num_loops: 1,
            start_stage_index: 0,
            end_stage_index: 0,
        };
        let mut current_loop_idx: Option<usize> = None;

        for (i, &stage_loop) in per_stage_loop.iter().enumerate().skip(1) {
            if stage_loop != current_loop_idx {
                current.end_stage_index = i - 1;
                self.execution_loops.push(current);
                current = match stage_loop {
                    None => FNiagaraSimStageExecutionLoopData {
                        num_loops_binding: String::new(),
                        num_loops: 1,
                        start_stage_index: i,
                        end_stage_index: i,
                    },
                    Some(li) => FNiagaraSimStageExecutionLoopData {
                        num_loops_binding: editor_loops[li].num_loops_binding_name.clone(),
                        num_loops: editor_loops[li].num_loops,
                        start_stage_index: i,
                        end_stage_index: i,
                    },
                };
                current_loop_idx = stage_loop;
            }
        }
        current.end_stage_index = num_stages - 1;
        self.execution_loops.push(current);
        loops_valid
    }
}
