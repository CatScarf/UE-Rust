use crate::navigation_system_types::{FNavBox, FNavigationLink};
use ue_core::transform::FVector;

/// Debug visualization proxy descriptor for navigation links matching UE 6 UNavLinkRenderingComponent.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UNavLinkRenderingComponent {
    pub cached_bounds: FNavBox,
    pub visible_in_editor: bool,
}

impl UNavLinkRenderingComponent {
    /// Build debug line segments `(start, end)` representing `links`.
    pub fn build_debug_segments(links: &[FNavigationLink]) -> Vec<(FVector, FVector)> {
        links.iter().map(|l| (l.left, l.right)).collect()
    }
}
