use crate::bt_decorator::UBTDecorator;

/// Counted or infinite loop decorator matching UE 6 UBTDecorator_Loop.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UBTDecorator_Loop {
    pub base: UBTDecorator,
    pub num_loops: i32,
    pub infinite_loop: bool,
    pub infinite_loop_timeout_time: f32,
    pub remaining_executions: i32,
    pub time_started: f64,
}

impl Default for UBTDecorator_Loop {
    /// Initialize loop decorator defaulting to 3 executions.
    fn default() -> Self {
        Self {
            base: UBTDecorator::default(),
            num_loops: 3,
            infinite_loop: false,
            infinite_loop_timeout_time: -1.0,
            remaining_executions: 3,
            time_started: 0.0,
        }
    }
}

impl UBTDecorator_Loop {
    /// Reset iteration counter at loop entry.
    pub fn on_node_activation(&mut self, world_time: f64) {
        self.remaining_executions = self.num_loops;
        self.time_started = world_time;
    }

    /// Advance loop state after child completion and return true to loop again.
    pub fn should_loop_again(&mut self, world_time: f64) -> bool {
        if self.infinite_loop {
            if self.infinite_loop_timeout_time > 0.0 {
                return (world_time - self.time_started) < self.infinite_loop_timeout_time as f64;
            }
            return true;
        }
        self.remaining_executions -= 1;
        self.remaining_executions > 0
    }
}
