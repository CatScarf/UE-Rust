use crate::bt_auxiliary_node::UBTAuxiliaryNode;

/// Base periodic branch service matching UE 6 UBTService.
#[derive(Debug, Clone, PartialEq)]
pub struct UBTService {
    pub base: UBTAuxiliaryNode,
    pub interval: f32,
    pub random_deviation: f32,
    pub call_tick_on_search_start: bool,
    pub restart_timer_on_each_activation: bool,
    pub next_tick_remaining: f32,
}

impl Default for UBTService {
    /// Initialize UE 6 service defaults (0.5s interval, 0.1s random deviation).
    fn default() -> Self {
        Self {
            base: UBTAuxiliaryNode {
                notify_tick: true,
                tick_intervals: true,
                ..UBTAuxiliaryNode::default()
            },
            interval: 0.5,
            random_deviation: 0.1,
            call_tick_on_search_start: false,
            restart_timer_on_each_activation: false,
            next_tick_remaining: 0.0,
        }
    }
}

impl UBTService {
    /// Advance service interval countdown by `delta_seconds` and return true when tick fires.
    pub fn tick_interval(&mut self, delta_seconds: f32, jitter_unit: f32) -> bool {
        self.next_tick_remaining -= delta_seconds;
        if self.next_tick_remaining <= 0.0 {
            let jitter = (jitter_unit.clamp(-1.0, 1.0)) * self.random_deviation;
            self.next_tick_remaining = (self.interval + jitter).max(0.01);
            return true;
        }
        false
    }
}
