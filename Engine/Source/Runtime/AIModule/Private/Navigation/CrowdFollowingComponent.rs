use crate::UPathFollowingComponent;
use ue_core::transform::FVector;

/// Crowd simulation quality tier matching UE 6 ECrowdAvoidanceQuality.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ECrowdAvoidanceQuality {
    Low = 0,
    #[default]
    Medium = 1,
    Good = 2,
    High = 3,
}

/// Crowd simulation runtime state matching UE 6 ECrowdSimulationState.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ECrowdSimulationState {
    #[default]
    Enabled = 0,
    ObstacleOnly = 1,
    Disabled = 2,
}

/// Path following component integrating Detour crowd steering matching UE 6 UCrowdFollowingComponent.
#[derive(Default)]
pub struct UCrowdFollowingComponent {
    pub base: UPathFollowingComponent,
    pub simulation_state: ECrowdSimulationState,
    pub avoidance_quality: ECrowdAvoidanceQuality,
    pub crowd_agent_move_direction: FVector,
    pub separation_weight: f32,
    pub collision_query_range: f32,
    pub path_optimization_range: f32,
    pub avoidance_range_multiplier: f32,
}

impl UCrowdFollowingComponent {
    /// Suspend or resume crowd simulation for this agent.
    pub fn set_crowd_simulation_state(&mut self, state: ECrowdSimulationState) {
        self.simulation_state = state;
    }

    /// Return true when active crowd steering is enabled.
    pub fn is_crowd_simulation_enabled(&self) -> bool {
        self.simulation_state == ECrowdSimulationState::Enabled
    }
}
