use crate::navigation_system_types::FNavBox;

/// Base component participating in navigation octree updates matching UE 6 UNavRelevantComponent.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UNavRelevantComponent {
    pub bounds: FNavBox,
    pub attach_to_owners_root: bool,
    pub cached_nav_parent_id: u64,
    pub navigation_relevancy_enabled: bool,
}

impl UNavRelevantComponent {
    /// Enable or disable navigation relevancy for this component.
    pub fn set_navigation_relevancy(&mut self, relevant: bool) {
        self.navigation_relevancy_enabled = relevant;
    }

    /// Return true when this component should be registered in the navigation octree.
    pub fn is_navigation_relevant(&self) -> bool {
        self.navigation_relevancy_enabled
    }

    /// Update cached navigation bounding box.
    pub fn calc_and_cache_bounds(&mut self, bounds: FNavBox) {
        self.bounds = bounds;
    }
}
