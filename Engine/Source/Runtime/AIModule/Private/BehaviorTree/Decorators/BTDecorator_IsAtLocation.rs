use crate::ai_perception_types::dist_sq_3d;
use crate::bt_decorator_blackboard_base::UBTDecorator_BlackboardBase;
use ue_core::transform::FVector;

/// Distance metric mode matching UE 6 FAIDistanceType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum FAIDistanceType {
    #[default]
    Distance3D = 0,
    Distance2D = 1,
    DistanceZ = 2,
}

/// Proximity threshold decorator matching UE 6 UBTDecorator_IsAtLocation.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UBTDecorator_IsAtLocation {
    pub base: UBTDecorator_BlackboardBase,
    pub acceptable_radius: f32,
    pub geometric_distance_type: FAIDistanceType,
    pub use_nav_agent_goal_location: bool,
    pub path_finding_based_test: bool,
}

impl Default for UBTDecorator_IsAtLocation {
    /// Initialize UE 6 IsAtLocation decorator with 50 cm default radius.
    fn default() -> Self {
        Self {
            base: UBTDecorator_BlackboardBase::default(),
            acceptable_radius: 50.0,
            geometric_distance_type: FAIDistanceType::Distance3D,
            use_nav_agent_goal_location: true,
            path_finding_based_test: true,
        }
    }
}

impl UBTDecorator_IsAtLocation {
    /// Evaluate whether `agent_loc` is within `acceptable_radius` of `goal_loc`.
    pub fn is_at_location(&self, agent_loc: FVector, goal_loc: FVector) -> bool {
        let r = self.acceptable_radius.max(0.0);
        let raw = match self.geometric_distance_type {
            FAIDistanceType::Distance3D => dist_sq_3d(agent_loc, goal_loc) <= r * r,
            FAIDistanceType::Distance2D => {
                let dx = goal_loc[0] - agent_loc[0];
                let dy = goal_loc[1] - agent_loc[1];
                (dx * dx + dy * dy) as f32 <= r * r
            }
            FAIDistanceType::DistanceZ => ((goal_loc[2] - agent_loc[2]).abs() as f32) <= r,
        };
        self.base.base.apply_inversion(raw)
    }
}
