use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;

/// Opens a named profiling bracket during RigVM execution matching UE 6 FRigUnit_StartProfilingTimer.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigUnitStartProfilingTimer;

impl FRigUnit for FRigUnitStartProfilingTimer {
    /// No-op execution hook for starting a profiling timer scope.
    fn execute(&mut self, _context: &mut FControlRigExecuteContext) {}
}

/// Closes a named profiling bracket and outputs elapsed time matching UE 6 FRigUnit_EndProfilingTimer.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FRigUnitEndProfilingTimer {
    pub number_of_measurements: i32,
    pub prefix: String,
    pub accumulated_time: f32,
    pub measurements_left: i32,
    pub is_initialized: bool,
}

impl FRigUnit for FRigUnitEndProfilingTimer {
    /// Advance measurement counters for the profiling bracket.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        if !self.is_initialized {
            self.measurements_left = self.number_of_measurements.max(1);
            self.accumulated_time = 0.0;
            self.is_initialized = true;
        }
        if self.measurements_left > 0 {
            self.accumulated_time += context.delta_time;
            self.measurements_left -= 1;
        }
    }
}
