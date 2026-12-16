use crate::blackboard_component::UBlackboardComponent;
use crate::bt_decorator_blackboard::UBTDecorator_Blackboard;

/// Conditional while-loop decorator matching UE 6 UBTDecorator_ConditionalLoop.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UBTDecorator_ConditionalLoop {
    pub base: UBTDecorator_Blackboard,
}

impl UBTDecorator_ConditionalLoop {
    /// Return true when the loop condition still holds after child completion.
    pub fn should_repeat(&self, blackboard: &UBlackboardComponent) -> bool {
        self.base.calculate_raw_condition_value(blackboard)
    }
}
