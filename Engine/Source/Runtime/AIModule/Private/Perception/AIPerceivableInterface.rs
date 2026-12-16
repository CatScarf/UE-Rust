use crate::ai_types::FGenericTeamId;
use ue_core::transform::FVector;

/// Target interface exposing perception location and team matching UE 6 IAIPerceivableInterface.
pub trait IAIPerceivableInterface {
    /// Return world-space location used by AI senses.
    fn get_perception_location(&self) -> FVector;

    /// Return generic team ID published by this perceivable target.
    fn get_perception_team_id(&self) -> FGenericTeamId {
        FGenericTeamId::NO_TEAM
    }
}
