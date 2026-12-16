use crate::bt_service::UBTService;

/// Blueprint-extensible behavior tree service matching UE 6 UBTService_BlueprintBase.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UBTService_BlueprintBase {
    pub base: UBTService,
    pub show_property_details: bool,
    pub show_event_details: bool,
    pub tick_count: u64,
}

impl UBTService_BlueprintBase {
    /// Trigger blueprint service tick counter when interval elapses.
    pub fn tick_node(&mut self, delta_seconds: f32) -> bool {
        if self.base.tick_interval(delta_seconds, 0.0) {
            self.tick_count = self.tick_count.saturating_add(1);
            return true;
        }
        false
    }
}
