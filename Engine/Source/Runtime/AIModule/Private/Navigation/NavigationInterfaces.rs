use ue_core::transform::FVector;

/// Interface for agents participating in Detour crowd simulation matching UE 6 ICrowdAgentInterface.
pub trait ICrowdAgentInterface {
    /// Return current agent world location.
    fn get_crowd_agent_location(&self) -> FVector;

    /// Return current agent linear velocity.
    fn get_crowd_agent_velocity(&self) -> FVector;

    /// Return agent collision `(radius, half_height)`.
    fn get_crowd_agent_collisions(&self) -> (f32, f32);

    /// Return agent maximum movement speed.
    fn get_crowd_agent_max_speed(&self) -> f32;

    /// Return crowd avoidance group bitmask.
    fn get_crowd_agent_avoidance_group(&self) -> i32 {
        1
    }

    /// Return crowd groups to avoid bitmask.
    fn get_crowd_agent_groups_to_avoid(&self) -> i32 {
        i32::MAX
    }
}
