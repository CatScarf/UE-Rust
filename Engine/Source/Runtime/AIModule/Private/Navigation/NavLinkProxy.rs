use navigation_system::nav_link_custom_component::UNavLinkCustomComponent;
use navigation_system::navigation_system_types::{FNavigationLink, FNavigationSegmentLink};
use ue_core::transform::FVector;

/// Placeable actor hosting static point/segment nav links and an optional smart link matching UE 6 ANavLinkProxy.
#[derive(Debug, Clone, PartialEq)]
pub struct ANavLinkProxy {
    pub point_links: Vec<FNavigationLink>,
    pub segment_links: Vec<FNavigationSegmentLink>,
    pub smart_link_comp: UNavLinkCustomComponent,
    pub smart_link_is_relevant: bool,
    pub last_smart_link_agent: Option<u64>,
    pub last_smart_link_destination: FVector,
}

impl Default for ANavLinkProxy {
    /// Construct a nav link proxy with one default point link and an inactive smart link matching UE 6.
    fn default() -> Self {
        let mut smart = UNavLinkCustomComponent::default();
        smart.base.set_navigation_relevancy(false);
        Self {
            point_links: vec![FNavigationLink::default()],
            segment_links: Vec::new(),
            smart_link_comp: smart,
            smart_link_is_relevant: false,
            last_smart_link_agent: None,
            last_smart_link_destination: [0.0; 3],
        }
    }
}

impl ANavLinkProxy {
    /// Enable or disable the attached smart link component.
    pub fn set_smart_link_enabled(&mut self, enabled: bool) {
        self.smart_link_comp.set_enabled(enabled);
    }

    /// Return true when the attached smart link is currently enabled.
    pub fn is_smart_link_enabled(&self) -> bool {
        self.smart_link_comp.link_enabled
    }

    /// Record arrival of `agent_id` at the smart link heading to `destination`.
    pub fn notify_smart_link_reached(&mut self, agent_id: u64, destination: FVector) {
        self.last_smart_link_agent = Some(agent_id);
        self.last_smart_link_destination = destination;
    }
}
