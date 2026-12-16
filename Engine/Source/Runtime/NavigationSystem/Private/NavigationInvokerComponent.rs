use crate::navigation_system_types::{FNavAgentSelector, FNavBox};
use ue_core::transform::FVector;

/// Invoker tile-generation priority matching UE 6 ENavigationInvokerPriority.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum ENavigationInvokerPriority {
    VeryLow = 1,
    Low = 2,
    #[default]
    Default = 3,
    High = 4,
    VeryHigh = 5,
}

/// Component requesting dynamic navmesh tile generation around its owner matching UE 6 UNavigationInvokerComponent.
#[derive(Debug, Clone, PartialEq)]
pub struct UNavigationInvokerComponent {
    pub tile_generation_radius: f32,
    pub tile_removal_radius: f32,
    pub supported_agents: FNavAgentSelector,
    pub priority: ENavigationInvokerPriority,
    pub is_active: bool,
}

impl Default for UNavigationInvokerComponent {
    /// Construct a navigation invoker with UE 6 defaults (`3000` gen, `5000` removal).
    fn default() -> Self {
        let mut selector = FNavAgentSelector::default();
        selector.mark_initialized();
        Self {
            tile_generation_radius: 3000.0,
            tile_removal_radius: 5000.0,
            supported_agents: selector,
            priority: ENavigationInvokerPriority::Default,
            is_active: true,
        }
    }
}

impl UNavigationInvokerComponent {
    /// Update generation and removal radii matching UE 6 SetGenerationRadii.
    pub fn set_generation_radii(&mut self, generation_radius: f32, removal_radius: f32) {
        self.tile_generation_radius = generation_radius.max(0.0);
        self.tile_removal_radius = removal_radius.max(self.tile_generation_radius);
    }

    /// Compute the active generation bounding box centered at `owner_location`.
    pub fn get_generation_bounds(&self, owner_location: FVector) -> FNavBox {
        let r = f64::from(self.tile_generation_radius);
        FNavBox::new(
            [
                owner_location[0] - r,
                owner_location[1] - r,
                owner_location[2] - r,
            ],
            [
                owner_location[0] + r,
                owner_location[1] + r,
                owner_location[2] + r,
            ],
        )
    }
}
