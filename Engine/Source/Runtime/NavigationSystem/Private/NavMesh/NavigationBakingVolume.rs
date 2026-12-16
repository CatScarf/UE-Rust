use crate::navigation_system_types::{FNavAgentSelector, FNavBox};

/// Volume controlling offline navigation data baking regions matching UE 6 ANavigationBakingVolume.
#[derive(Debug, Clone, PartialEq)]
pub struct ANavigationBakingVolume {
    pub bounds: FNavBox,
    pub supported_agents: FNavAgentSelector,
    pub bake_enabled: bool,
}

impl Default for ANavigationBakingVolume {
    /// Construct an enabled navigation baking volume.
    fn default() -> Self {
        let mut selector = FNavAgentSelector::default();
        selector.mark_initialized();
        Self {
            bounds: FNavBox::default(),
            supported_agents: selector,
            bake_enabled: true,
        }
    }
}
