use navigation_system::base_generated_nav_links_proxy::UBaseGeneratedNavLinksProxy;
use ue_core::transform::FVector;

/// AIModule runtime proxy handling generated off-mesh link smart callbacks matching UE 6 UGeneratedNavLinksProxy.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UGeneratedNavLinksProxy {
    pub base: UBaseGeneratedNavLinksProxy,
    pub last_agent_id: Option<u64>,
    pub last_destination: FVector,
}

impl UGeneratedNavLinksProxy {
    /// Notify that `agent_id` reached the start of this generated link heading toward `destination`.
    pub fn receive_smart_link_reached(&mut self, agent_id: u64, destination: FVector) {
        self.last_agent_id = Some(agent_id);
        self.last_destination = destination;
    }
}
