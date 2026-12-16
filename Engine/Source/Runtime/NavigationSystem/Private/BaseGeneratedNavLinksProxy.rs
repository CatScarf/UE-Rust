use crate::navigation_interfaces::INavLinkCustomInterface;
use ue_core::transform::FVector;

/// Base proxy object representing procedurally generated navmesh links matching UE 6 UBaseGeneratedNavLinksProxy.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UBaseGeneratedNavLinksProxy {
    pub link_proxy_id: u64,
    pub owner_id: u64,
    pub start: FVector,
    pub end: FVector,
    pub enabled: bool,
}

impl INavLinkCustomInterface for UBaseGeneratedNavLinksProxy {
    /// Return the generated link proxy ID.
    fn get_link_id(&self) -> u64 {
        self.link_proxy_id
    }

    /// Update the generated link proxy ID.
    fn update_link_id(&mut self, new_unique_id: u64) {
        self.link_proxy_id = new_unique_id;
    }

    /// Return true when this generated link proxy is enabled.
    fn is_link_pathfinding_allowed(&self, _querier_id: u64) -> bool {
        self.enabled
    }

    /// Return the start and end positions of this generated link.
    fn get_link_endpoints(&self) -> (FVector, FVector) {
        (self.start, self.end)
    }
}
