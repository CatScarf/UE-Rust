use crate::bt_decorator::UBTDecorator;

/// Branch execution timeout decorator matching UE 6 UBTDecorator_TimeLimit.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UBTDecorator_TimeLimit {
    pub base: UBTDecorator,
    pub time_limit: f32,
    pub elapsed: f32,
}

impl Default for UBTDecorator_TimeLimit {
    /// Initialize time limit decorator with UE 6 default 5.0s limit.
    fn default() -> Self {
        Self {
            base: UBTDecorator::default(),
            time_limit: 5.0,
            elapsed: 0.0,
        }
    }
}

impl UBTDecorator_TimeLimit {
    /// Reset elapsed timer on branch entry.
    pub fn on_node_activation(&mut self) {
        self.elapsed = 0.0;
    }

    /// Advance elapsed time and return true when the branch should fail due to timeout.
    pub fn tick_node(&mut self, delta_seconds: f32) -> bool {
        self.elapsed += delta_seconds;
        self.elapsed >= self.time_limit
    }
}
