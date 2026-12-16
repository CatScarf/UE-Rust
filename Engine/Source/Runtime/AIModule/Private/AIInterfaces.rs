use crate::ai_types::{ETeamAttitude, FGenericTeamId};

/// Generic team agent interface matching UE 6 IGenericTeamAgentInterface.
pub trait IGenericTeamAgentInterface {
    /// Assign a generic team ID to this agent.
    fn set_generic_team_id(&mut self, team_id: FGenericTeamId);

    /// Retrieve this agent's generic team ID.
    fn get_generic_team_id(&self) -> FGenericTeamId;

    /// Evaluate attitude toward `other_team`.
    fn get_team_attitude_towards(&self, other_team: FGenericTeamId) -> ETeamAttitude {
        FGenericTeamId::get_attitude(self.get_generic_team_id(), other_team)
    }
}

/// Resource lock owner interface matching UE 6 IAIResourceInterface.
pub trait IAIResourceInterface {
    /// Lock AI logic or movement resource at the given priority bit.
    fn lock_resource(&mut self, priority: u8);

    /// Clear AI resource lock at the given priority bit.
    fn clear_resource_lock(&mut self, priority: u8);
}
