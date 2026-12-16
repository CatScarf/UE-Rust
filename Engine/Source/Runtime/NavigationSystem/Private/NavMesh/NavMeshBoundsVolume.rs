use crate::navigation_system_types::{FNavAgentSelector, FNavBox};

/// World volume defining a region where navmesh tiles are generated matching UE 6 ANavMeshBoundsVolume.
#[derive(Debug, Clone, PartialEq)]
pub struct ANavMeshBoundsVolume {
    pub bounds: FNavBox,
    pub supported_agents: FNavAgentSelector,
}

impl Default for ANavMeshBoundsVolume {
    /// Construct a navmesh bounds volume supporting all agents.
    fn default() -> Self {
        let mut selector = FNavAgentSelector::default();
        selector.mark_initialized();
        Self {
            bounds: FNavBox::default(),
            supported_agents: selector,
        }
    }
}
