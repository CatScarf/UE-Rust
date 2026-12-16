use crate::navigation_system_types::{FNavigationLink, FNavigationSegmentLink};
use ue_core::transform::FVector;

/// Interface for objects providing custom navigation links matching UE 6 INavLinkCustomInterface.
pub trait INavLinkCustomInterface {
    /// Return the globally unique navigation link ID.
    fn get_link_id(&self) -> u64;

    /// Update the globally unique navigation link ID.
    fn update_link_id(&mut self, new_unique_id: u64);

    /// Return true when this custom link is currently traversable.
    fn is_link_pathfinding_allowed(&self, querier_id: u64) -> bool;

    /// Collect the world-space start and end points of this link.
    fn get_link_endpoints(&self) -> (FVector, FVector);
}

/// Interface for actors or components hosting static navigation links matching UE 6 INavLinkHostInterface.
pub trait INavLinkHostInterface {
    /// Collect simple point links and segment links into `out_links` and `out_segments`.
    fn get_navigation_links_classes(&self) -> Vec<String>;

    /// Append this host's navigation links into the supplied vectors.
    fn get_navigation_links_coord_systems(
        &self,
        out_links: &mut Vec<FNavigationLink>,
        out_segments: &mut Vec<FNavigationSegmentLink>,
    ) -> bool;
}

/// Interface for navigation graph node owners matching UE 6 INavNodeInterface.
pub trait INavNodeInterface {
    /// Return the owning node world position.
    fn get_nav_node_location(&self) -> FVector;
}
