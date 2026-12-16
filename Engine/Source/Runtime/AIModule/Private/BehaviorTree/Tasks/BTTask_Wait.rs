use crate::behavior_tree_types::EBTNodeResult;
use crate::bt_task_node::UBTTaskNode;

/// Timed delay task with random deviation matching UE 6 UBTTask_Wait.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UBTTask_Wait {
    pub base: UBTTaskNode,
    pub wait_time: f32,
    pub random_deviation: f32,
    pub remaining_wait_time: f32,
}

impl Default for UBTTask_Wait {
    /// Initialize wait task with UE 6 default 5.0s wait time.
    fn default() -> Self {
        Self {
            base: UBTTaskNode::new("Wait"),
            wait_time: 5.0,
            random_deviation: 0.0,
            remaining_wait_time: 0.0,
        }
    }
}

impl UBTTask_Wait {
    /// Begin wait countdown applying `jitter_unit` in `[-1, 1]`.
    pub fn execute_task(&mut self, jitter_unit: f32) -> EBTNodeResult {
        let jitter = jitter_unit.clamp(-1.0, 1.0) * self.random_deviation;
        self.remaining_wait_time = (self.wait_time + jitter).max(0.0);
        if self.remaining_wait_time <= 0.0 {
            EBTNodeResult::Succeeded
        } else {
            EBTNodeResult::InProgress
        }
    }

    /// Tick remaining wait time and succeed once countdown reaches zero.
    pub fn tick_task(&mut self, delta_seconds: f32) -> EBTNodeResult {
        self.remaining_wait_time -= delta_seconds;
        if self.remaining_wait_time <= 0.0 {
            EBTNodeResult::Succeeded
        } else {
            EBTNodeResult::InProgress
        }
    }
}
