use crate::ai_perception_system::UAIPerceptionSystem;
use crate::ai_sense_hearing::FAINoiseEvent;
use crate::ai_types::FGenericTeamId;
use crate::behavior_tree_types::EBTNodeResult;
use crate::bt_task_node::UBTTaskNode;
use ue_core::transform::FVector;

/// Noise-emitting task matching UE 6 UBTTask_MakeNoise.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UBTTask_MakeNoise {
    pub base: UBTTaskNode,
    pub loudness: f32,
}

impl Default for UBTTask_MakeNoise {
    /// Initialize noise task with unit loudness.
    fn default() -> Self {
        Self {
            base: UBTTaskNode::new("MakeNoise"),
            loudness: 1.0,
        }
    }
}

impl UBTTask_MakeNoise {
    /// Emit a hearing noise event at `pawn_location` into `perception_system`.
    pub fn execute_task(
        &self,
        perception_system: &mut UAIPerceptionSystem,
        instigator_id: u64,
        instigator_team: FGenericTeamId,
        pawn_location: FVector,
    ) -> EBTNodeResult {
        perception_system.report_noise(FAINoiseEvent {
            noise_location: pawn_location,
            loudness: self.loudness,
            instigator_id,
            instigator_team,
            ..FAINoiseEvent::default()
        });
        EBTNodeResult::Succeeded
    }
}
