use crate::behavior_tree_types::EBTNodeResult;
use crate::bt_task_node::UBTTaskNode;

/// Skeletal animation playback task matching UE 6 UBTTask_PlayAnimation.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UBTTask_PlayAnimation {
    pub base: UBTTaskNode,
    pub animation_asset_name: String,
    pub looping: bool,
    pub non_blocking: bool,
    pub duration_seconds: f32,
    pub elapsed_seconds: f32,
}

impl UBTTask_PlayAnimation {
    /// Start animation playback and return `Succeeded` if non-blocking or `InProgress`.
    pub fn execute_task(&mut self) -> EBTNodeResult {
        if self.animation_asset_name.is_empty() {
            return EBTNodeResult::Failed;
        }
        self.elapsed_seconds = 0.0;
        if self.non_blocking || self.duration_seconds <= 0.0 {
            EBTNodeResult::Succeeded
        } else {
            EBTNodeResult::InProgress
        }
    }

    /// Advance animation timer when blocking playback is active.
    pub fn tick_task(&mut self, delta_seconds: f32) -> EBTNodeResult {
        self.elapsed_seconds += delta_seconds;
        if !self.looping && self.elapsed_seconds >= self.duration_seconds {
            EBTNodeResult::Succeeded
        } else {
            EBTNodeResult::InProgress
        }
    }
}
