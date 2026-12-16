use crate::rig_vm_struct::FRigVMStructMeta;

/// Counted loop control-flow node matching UE 6 FRigVMFunction_ForLoopCount.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigVMFunctionForLoopCount {
    pub block_to_run: String,
    pub count: i32,
    pub index: i32,
    pub ratio: f32,
}

impl Default for FRigVMFunctionForLoopCount {
    /// Construct a ForLoopCount with UE 6 default Count=1.
    fn default() -> Self {
        Self {
            block_to_run: String::new(),
            count: 1,
            index: 0,
            ratio: 0.0,
        }
    }
}

impl FRigVMFunctionForLoopCount {
    /// Return ordered control-flow blocks: Execute, Completed.
    pub fn get_control_flow_blocks() -> [&'static str; 2] {
        [
            FRigVMStructMeta::EXECUTE,
            FRigVMStructMeta::CONTROL_FLOW_COMPLETED,
        ]
    }

    /// Compute normalized progress ratio matching UE 6 FRigVMStruct::GetRatioFromIndex.
    pub fn get_ratio_from_index(index: i32, count: i32) -> f32 {
        if count <= 1 {
            0.0
        } else {
            (index as f32 / (count - 1) as f32).clamp(0.0, 1.0)
        }
    }

    /// Step the loop state machine matching UE 6 FRigVMFunction_ForLoopCount_Execute.
    pub fn execute(&mut self) {
        if self.block_to_run.is_empty() || self.block_to_run.eq_ignore_ascii_case("None") {
            self.index = 0;
            self.block_to_run = FRigVMStructMeta::EXECUTE.to_string();
        } else if self.block_to_run == FRigVMStructMeta::EXECUTE {
            self.index += 1;
        }
        if self.index == self.count {
            self.block_to_run = FRigVMStructMeta::CONTROL_FLOW_COMPLETED.to_string();
        }
        self.ratio = Self::get_ratio_from_index(self.index, self.count);
    }
}
