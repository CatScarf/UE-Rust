use crate::behavior_tree_types::EBTNodeResult;
use crate::bt_task_blackboard_base::UBTTask_BlackboardBase;
use ue_core::transform::FVector;

/// Facing alignment task matching UE 6 UBTTask_RotateToFaceBBEntry.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UBTTask_RotateToFaceBBEntry {
    pub base: UBTTask_BlackboardBase,
    pub precision_deg: f32,
    pub precision_dot: f32,
}

impl Default for UBTTask_RotateToFaceBBEntry {
    /// Initialize rotation task with UE 6 default 10-degree alignment tolerance.
    fn default() -> Self {
        let deg = 10.0_f32;
        Self {
            base: UBTTask_BlackboardBase::default(),
            precision_deg: deg,
            precision_dot: deg.to_radians().cos(),
        }
    }
}

impl UBTTask_RotateToFaceBBEntry {
    /// Update alignment tolerance angle in degrees and refresh cached cosine threshold.
    pub fn set_precision(&mut self, precision_deg: f32) {
        self.precision_deg = precision_deg;
        self.precision_dot = precision_deg.to_radians().cos();
    }

    /// Evaluate whether 2D forward vector `pawn_forward` faces `target_loc` from `pawn_loc`.
    pub fn check_facing(
        &self,
        pawn_loc: FVector,
        pawn_forward: FVector,
        target_loc: FVector,
    ) -> EBTNodeResult {
        let dx = target_loc[0] - pawn_loc[0];
        let dy = target_loc[1] - pawn_loc[1];
        let d_len = (dx * dx + dy * dy).sqrt();
        let f_len = (pawn_forward[0] * pawn_forward[0] + pawn_forward[1] * pawn_forward[1]).sqrt();
        if d_len <= 1e-4 || f_len <= 1e-4 {
            return EBTNodeResult::Succeeded;
        }
        let dot = ((dx * pawn_forward[0] + dy * pawn_forward[1]) / (d_len * f_len)) as f32;
        if dot >= self.precision_dot {
            EBTNodeResult::Succeeded
        } else {
            EBTNodeResult::InProgress
        }
    }
}
