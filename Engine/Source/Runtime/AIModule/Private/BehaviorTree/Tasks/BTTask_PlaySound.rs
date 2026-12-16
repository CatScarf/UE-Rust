use crate::behavior_tree_types::EBTNodeResult;
use crate::bt_task_node::UBTTaskNode;

/// Sound cue playback task matching UE 6 UBTTask_PlaySound.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UBTTask_PlaySound {
    pub base: UBTTaskNode,
    pub sound_to_play: String,
}

impl UBTTask_PlaySound {
    /// Validate configured sound asset and report immediate execution status.
    pub fn execute_task(&self) -> EBTNodeResult {
        if self.sound_to_play.is_empty() {
            EBTNodeResult::Failed
        } else {
            EBTNodeResult::Succeeded
        }
    }
}
