use crate::rig_vm_struct::FRigVMStructMeta;

/// Small epsilon matching UE 6 SMALL_NUMBER (1e-8) used by ControlFlowTimer.
const SMALL_NUMBER: f32 = 1.0e-8;

/// Conditional control-flow branch node matching UE 6 FRigVMFunction_ControlFlowBranch.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigVMFunctionControlFlowBranch {
    pub condition: bool,
    pub block_to_run: String,
}

impl FRigVMFunctionControlFlowBranch {
    pub const TRUE_BLOCK: &str = "True";
    pub const FALSE_BLOCK: &str = "False";

    /// Return ordered control-flow blocks: True, False, Completed.
    pub fn get_control_flow_blocks() -> [&'static str; 3] {
        [
            Self::TRUE_BLOCK,
            Self::FALSE_BLOCK,
            FRigVMStructMeta::CONTROL_FLOW_COMPLETED,
        ]
    }

    /// Advance branch state: None -> True/False -> Completed.
    pub fn execute(&mut self) {
        if self.block_to_run.is_empty() || self.block_to_run.eq_ignore_ascii_case("None") {
            self.block_to_run = if self.condition {
                Self::TRUE_BLOCK.to_string()
            } else {
                Self::FALSE_BLOCK.to_string()
            };
        } else {
            self.block_to_run = FRigVMStructMeta::CONTROL_FLOW_COMPLETED.to_string();
        }
    }
}

/// One-shot control-flow node matching UE 6 FRigVMFunction_ControlFlowRunOnce.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigVMFunctionControlFlowRunOnce {
    pub block_to_run: String,
    pub has_run: bool,
}

impl FRigVMFunctionControlFlowRunOnce {
    pub const ONCE_BLOCK: &str = "Once";

    /// Return ordered control-flow blocks: Once, Completed.
    pub fn get_control_flow_blocks() -> [&'static str; 2] {
        [Self::ONCE_BLOCK, FRigVMStructMeta::CONTROL_FLOW_COMPLETED]
    }

    /// Advance run-once state: executes Once on first entry, then Completed thereafter.
    pub fn execute(&mut self) {
        if (self.block_to_run.is_empty() || self.block_to_run.eq_ignore_ascii_case("None"))
            && !self.has_run
        {
            self.block_to_run = Self::ONCE_BLOCK.to_string();
            self.has_run = true;
            return;
        }
        self.block_to_run = FRigVMStructMeta::CONTROL_FLOW_COMPLETED.to_string();
    }
}

/// Timer-driven control-flow node matching UE 6 FRigVMFunction_ControlFlowTimer.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigVMFunctionControlFlowTimer {
    pub reset: bool,
    pub speed: f32,
    pub duration: f32,
    pub repeats: bool,
    pub time: f32,
    pub ratio: f32,
    pub block_to_run: String,
    pub accumulated_value: f32,
    pub is_initialized: bool,
    pub just_started: bool,
    pub is_running: bool,
    pub just_finished: bool,
}

impl Default for FRigVMFunctionControlFlowTimer {
    /// Construct a timer control-flow node with UE 6 defaults (Speed=1, Duration=1).
    fn default() -> Self {
        Self {
            reset: false,
            speed: 1.0,
            duration: 1.0,
            repeats: false,
            time: 0.0,
            ratio: 0.0,
            block_to_run: String::new(),
            accumulated_value: 0.0,
            is_initialized: false,
            just_started: false,
            is_running: false,
            just_finished: false,
        }
    }
}

impl FRigVMFunctionControlFlowTimer {
    pub const JUST_STARTED_BLOCK: &str = "JustStarted";
    pub const IS_RUNNING_BLOCK: &str = "IsRunning";
    pub const JUST_FINISHED_BLOCK: &str = "JustFinished";

    /// Return ordered control-flow blocks: JustStarted, IsRunning, JustFinished, Completed.
    pub fn get_control_flow_blocks() -> [&'static str; 4] {
        [
            Self::JUST_STARTED_BLOCK,
            Self::IS_RUNNING_BLOCK,
            Self::JUST_FINISHED_BLOCK,
            FRigVMStructMeta::CONTROL_FLOW_COMPLETED,
        ]
    }

    /// Advance the timer state machine using UE 6 TimerValue + ControlFlowTimer transitions.
    pub fn execute(&mut self, delta_time: f32) {
        if self.block_to_run.is_empty() || self.block_to_run.eq_ignore_ascii_case("None") {
            self.step_timer_value(delta_time);
            if self.just_started {
                self.block_to_run = Self::JUST_STARTED_BLOCK.to_string();
                return;
            }
            if self.is_running {
                self.block_to_run = Self::IS_RUNNING_BLOCK.to_string();
                return;
            }
            if self.just_finished {
                self.block_to_run = Self::JUST_FINISHED_BLOCK.to_string();
                return;
            }
        }
        if self.block_to_run == Self::JUST_STARTED_BLOCK && self.is_running {
            self.block_to_run = Self::IS_RUNNING_BLOCK.to_string();
            return;
        }
        if self.block_to_run == Self::IS_RUNNING_BLOCK && self.just_finished {
            self.block_to_run = Self::JUST_FINISHED_BLOCK.to_string();
            return;
        }
        self.block_to_run = FRigVMStructMeta::CONTROL_FLOW_COMPLETED.to_string();
    }

    /// Evaluate UE 6 FRigVMFunction_TimerValue::StaticExecute inline.
    fn step_timer_value(&mut self, delta_time: f32) {
        if !self.is_initialized || self.reset {
            self.accumulated_value = 0.0;
            self.is_initialized = true;
            self.is_running = true;
        }
        let abs_duration = self.duration.abs();
        if !self.is_running || abs_duration < SMALL_NUMBER {
            self.just_started = false;
            self.just_finished = false;
        } else {
            self.just_started = self.accumulated_value < SMALL_NUMBER;
            self.is_running = self.accumulated_value < abs_duration + SMALL_NUMBER;
            self.accumulated_value += delta_time * self.speed;
            self.just_finished = self.accumulated_value > abs_duration - SMALL_NUMBER;
            if self.just_finished {
                self.is_running = false;
            }
        }
        self.time = self.accumulated_value.clamp(0.0, abs_duration);
        self.ratio = if abs_duration < SMALL_NUMBER {
            0.0
        } else {
            (self.time / abs_duration).clamp(0.0, 1.0)
        };
        if self.just_finished {
            if self.repeats {
                self.accumulated_value = 0.0;
                self.is_running = true;
            } else {
                self.is_running = false;
            }
        }
    }
}
