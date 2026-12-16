/// Delta time getter node matching UE 6 FRigVMFunction_GetDeltaTime.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FRigVMFunctionGetDeltaTime {
    pub result: f32,
}

impl FRigVMFunctionGetDeltaTime {
    /// Copy delta time from the execute context into Result.
    pub fn execute(&mut self, delta_time: f32) {
        self.result = delta_time;
    }
}

/// Absolute time getter node matching UE 6 FRigVMFunction_GetAbsoluteTime.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FRigVMFunctionGetAbsoluteTime {
    pub result: f32,
}

impl FRigVMFunctionGetAbsoluteTime {
    /// Copy absolute time from the execute context into Result.
    pub fn execute(&mut self, absolute_time: f32) {
        self.result = absolute_time;
    }
}
