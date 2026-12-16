use std::cmp::Ordering;

/// Debugger stepping mode matching UE 6 ERigVMStepMode.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ERigVMStepMode {
    #[default]
    None,
    Stopped,
    Forward,
    Into,
    Out,
    RunTo,
}

/// Active debugger step condition matching UE 6 FRigVMStepCondition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FRigVMStepCondition {
    pub mode: ERigVMStepMode,
    pub origin_instruction: i32,
    pub target_instruction: i32,
    pub has_passed_origin: bool,
    pub origin_callstack_path: Vec<i32>,
    pub origin_iteration_path: Vec<i32>,
}

impl Default for FRigVMStepCondition {
    /// Construct an inactive step condition with -1 sentinels.
    fn default() -> Self {
        Self {
            mode: ERigVMStepMode::None,
            origin_instruction: -1,
            target_instruction: -1,
            has_passed_origin: false,
            origin_callstack_path: Vec::new(),
            origin_iteration_path: Vec::new(),
        }
    }
}

impl FRigVMStepCondition {
    /// Format the step condition state matching UE 6 FRigVMStepCondition::ToString.
    pub fn format_condition(&self) -> String {
        let mode_name = match self.mode {
            ERigVMStepMode::None => "None",
            ERigVMStepMode::Stopped => "Stopped",
            ERigVMStepMode::Forward => "Forward",
            ERigVMStepMode::Into => "Into",
            ERigVMStepMode::Out => "Out",
            ERigVMStepMode::RunTo => "RunTo",
        };
        let cs: Vec<String> = self
            .origin_callstack_path
            .iter()
            .map(i32::to_string)
            .collect();
        let it: Vec<String> = self
            .origin_iteration_path
            .iter()
            .map(i32::to_string)
            .collect();
        format!(
            "Mode={}, OriginInstr={}, TargetInstr={}, PassedOrigin={}, Callstack=[{}], IterPath=[{}]",
            mode_name,
            self.origin_instruction,
            self.target_instruction,
            i32::from(self.has_passed_origin),
            cs.join(", "),
            it.join(", ")
        )
    }
}

/// Debugger state machine matching UE 6 FRigVMDebugInfo.
#[derive(Debug, Default, Clone)]
pub struct FRigVMDebugInfo {
    step_condition: FRigVMStepCondition,
}

impl FRigVMDebugInfo {
    /// Construct an inactive RigVM debugger state.
    pub fn new() -> Self {
        Self::default()
    }

    /// Reset stepping mode and origin context.
    pub fn reset(&mut self) {
        self.step_condition = FRigVMStepCondition::default();
    }

    /// Return true when any step or breakpoint mode is active.
    pub fn is_active(&self) -> bool {
        self.step_condition.mode != ERigVMStepMode::None
    }

    /// Request stepping to the next instruction at the same or shallower callstack depth.
    pub fn step_forward(&mut self) {
        self.step_condition.mode = ERigVMStepMode::Forward;
    }

    /// Request stepping into the next callable or instruction.
    pub fn step_into(&mut self) {
        self.step_condition.mode = ERigVMStepMode::Into;
    }

    /// Request stepping out of the current callable.
    pub fn step_out(&mut self) {
        self.step_condition.mode = ERigVMStepMode::Out;
    }

    /// Run until the target instruction index is reached.
    pub fn run_to_instruction(&mut self, instruction: i32) {
        self.step_condition.mode = ERigVMStepMode::RunTo;
        self.step_condition.target_instruction = instruction;
    }

    /// Clear the passed-origin latch at the beginning of an execution pass.
    pub fn begin_execution(&mut self) {
        self.step_condition.has_passed_origin = false;
    }

    /// Borrow the current step condition.
    pub fn step_condition(&self) -> &FRigVMStepCondition {
        &self.step_condition
    }

    /// Replace the active step condition.
    pub fn set_step_condition(&mut self, condition: FRigVMStepCondition) {
        self.step_condition = condition;
    }

    /// Evaluate whether execution should halt at the current callstack, loop path, and instruction.
    pub fn should_stop(
        &mut self,
        callstack_path: &[i32],
        iteration_path: &[i32],
        current_instruction: i32,
    ) -> bool {
        let cs_cmp = Self::compare_callstack_path(
            callstack_path,
            &self.step_condition.origin_callstack_path,
        );
        let iter_cmp = Self::compare_iteration_path(
            iteration_path,
            &self.step_condition.origin_iteration_path,
        );

        if !self.step_condition.has_passed_origin
            && matches!(
                self.step_condition.mode,
                ERigVMStepMode::Into | ERigVMStepMode::Forward | ERigVMStepMode::Out
            )
            && cs_cmp == 0
            && current_instruction == self.step_condition.origin_instruction
            && iter_cmp == 0
        {
            self.step_condition.has_passed_origin = true;
        }

        match self.step_condition.mode {
            ERigVMStepMode::None => false,
            ERigVMStepMode::Stopped => {
                current_instruction == self.step_condition.origin_instruction
                    && cs_cmp == 0
                    && iter_cmp == 0
            }
            ERigVMStepMode::Into => {
                if !self.step_condition.has_passed_origin {
                    return false;
                }
                if cs_cmp != 0
                    || (cs_cmp == 0
                        && (iter_cmp > 0
                            || (iter_cmp == 0
                                && current_instruction > self.step_condition.origin_instruction)))
                {
                    self.transition_to_stopped(callstack_path, iteration_path, current_instruction);
                    return true;
                }
                false
            }
            ERigVMStepMode::Forward => {
                if !self.step_condition.has_passed_origin {
                    return false;
                }
                if cs_cmp > 0
                    || (cs_cmp == 0
                        && (iter_cmp > 0
                            || (iter_cmp == 0
                                && current_instruction > self.step_condition.origin_instruction)))
                {
                    self.transition_to_stopped(callstack_path, iteration_path, current_instruction);
                    return true;
                }
                false
            }
            ERigVMStepMode::Out => {
                if !self.step_condition.has_passed_origin {
                    return false;
                }
                if cs_cmp > 0 {
                    self.transition_to_stopped(callstack_path, iteration_path, current_instruction);
                    return true;
                }
                false
            }
            ERigVMStepMode::RunTo => {
                if current_instruction == self.step_condition.target_instruction {
                    self.transition_to_stopped(callstack_path, iteration_path, current_instruction);
                    return true;
                }
                false
            }
        }
    }

    /// Park the debugger in Stopped mode and snapshot the current callstack and iteration paths.
    fn transition_to_stopped(
        &mut self,
        callstack_path: &[i32],
        iteration_path: &[i32],
        current_instruction: i32,
    ) {
        self.step_condition.mode = ERigVMStepMode::Stopped;
        self.step_condition.origin_instruction = current_instruction;
        self.step_condition.target_instruction = -1;
        self.step_condition.origin_callstack_path = callstack_path.to_vec();
        self.step_condition.origin_iteration_path = iteration_path.to_vec();
    }

    /// Compare current callstack against origin (-1 deeper/before, 0 equal, +1 shallower/past).
    pub fn compare_callstack_path(current: &[i32], origin: &[i32]) -> i32 {
        for (&cur, &orig) in current.iter().zip(origin.iter()) {
            match cur.cmp(&orig) {
                Ordering::Greater => return 1,
                Ordering::Less => return -1,
                Ordering::Equal => {}
            }
        }
        match current.len().cmp(&origin.len()) {
            Ordering::Greater => -1,
            Ordering::Less => 1,
            Ordering::Equal => 0,
        }
    }

    /// Compare active loop iteration indices against origin matching CompareIterationPath.
    pub fn compare_iteration_path(current: &[i32], origin: &[i32]) -> i32 {
        for (&cur, &orig) in current.iter().zip(origin.iter()) {
            match cur.cmp(&orig) {
                Ordering::Greater => return 1,
                Ordering::Less => return -1,
                Ordering::Equal => {}
            }
        }
        if current.len() < origin.len() { 1 } else { 0 }
    }
}
