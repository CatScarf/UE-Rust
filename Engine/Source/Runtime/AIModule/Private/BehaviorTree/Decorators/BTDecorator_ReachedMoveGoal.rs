use crate::EPathFollowingResult;
use crate::ai_controller::AAIController;
use crate::bt_decorator::UBTDecorator;

/// Move-goal arrival check decorator matching UE 6 UBTDecorator_ReachedMoveGoal.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UBTDecorator_ReachedMoveGoal {
    pub base: UBTDecorator,
}

impl UBTDecorator_ReachedMoveGoal {
    /// Return true when `controller`'s path-following component reached its goal.
    pub fn calculate_raw_condition_value(&self, controller: &AAIController) -> bool {
        let raw = controller.get_move_status() == EPathFollowingResult::Success;
        self.base.apply_inversion(raw)
    }
}
