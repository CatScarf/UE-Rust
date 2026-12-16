use crate::ai_controller::{AAIController, FFocusItem};
use crate::blackboard_component::UBlackboardComponent;
use crate::bt_service_blackboard_base::UBTService_BlackboardBase;

/// Service setting AIController focal target from a blackboard key matching UE 6 UBTService_DefaultFocus.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UBTService_DefaultFocus {
    pub base: UBTService_BlackboardBase,
    pub focus_priority: usize,
}

impl Default for UBTService_DefaultFocus {
    /// Initialize default focus service at Gameplay focus priority (`2`).
    fn default() -> Self {
        Self {
            base: UBTService_BlackboardBase::default(),
            focus_priority: 2,
        }
    }
}

impl UBTService_DefaultFocus {
    /// Apply blackboard focus vector or actor ID to `controller` when branch becomes relevant.
    pub fn on_become_relevant(
        &self,
        controller: &mut AAIController,
        blackboard: &UBlackboardComponent,
    ) {
        let key = &self.base.blackboard_key.selected_key_name;
        if let Some(actor_id) = blackboard.get_value_as_object(key) {
            if controller.focus_stack.len() <= self.focus_priority {
                controller
                    .focus_stack
                    .resize(self.focus_priority + 1, FFocusItem::default());
            }
            controller.focus_stack[self.focus_priority] = FFocusItem {
                actor_id: Some(actor_id),
                position: None,
            };
        } else if let Some(loc) = blackboard.get_value_as_vector(key) {
            controller.set_focal_point(loc, self.focus_priority);
        }
    }

    /// Clear focus at this service's priority when branch ceases relevance.
    pub fn on_cease_relevant(&self, controller: &mut AAIController) {
        controller.clear_focus(self.focus_priority);
    }
}
