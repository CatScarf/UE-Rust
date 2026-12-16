use crate::nav_relevant_component::UNavRelevantComponent;
use crate::navigation_interfaces::INavLinkCustomInterface;
use crate::navigation_system_types::{
    ENavLinkDirection, FAreaNavModifier, FCompositeNavModifier, FNavBox,
};
use ue_core::transform::FVector;

/// Smart runtime-toggleable navigation link component matching UE 6 UNavLinkCustomComponent.
#[derive(Debug, Clone, PartialEq)]
pub struct UNavLinkCustomComponent {
    pub base: UNavRelevantComponent,
    pub custom_link_id: u64,
    pub auxiliary_custom_link_id: u64,
    pub link_relative_start: FVector,
    pub link_relative_end: FVector,
    pub link_direction: ENavLinkDirection,
    pub use_segment_link: bool,
    pub enabled_area_class: String,
    pub disabled_area_class: String,
    pub obstacle_area_class: String,
    pub obstacle_extent: FVector,
    pub link_enabled: bool,
    pub create_box_obstacle: bool,
    pub broadcast_radius: f32,
    pub broadcast_interval: f32,
}

impl Default for UNavLinkCustomComponent {
    /// Construct a smart nav link with UE 6 default endpoints `(70, 0, 0)` to `(-70, 0, 0)`.
    fn default() -> Self {
        Self {
            base: UNavRelevantComponent {
                navigation_relevancy_enabled: true,
                ..UNavRelevantComponent::default()
            },
            custom_link_id: 0,
            auxiliary_custom_link_id: 0,
            link_relative_start: [70.0, 0.0, 0.0],
            link_relative_end: [-70.0, 0.0, 0.0],
            link_direction: ENavLinkDirection::BothWays,
            use_segment_link: false,
            enabled_area_class: "NavArea_Default".to_string(),
            disabled_area_class: "NavArea_Null".to_string(),
            obstacle_area_class: "NavArea_Null".to_string(),
            obstacle_extent: [50.0, 50.0, 50.0],
            link_enabled: true,
            create_box_obstacle: false,
            broadcast_radius: 0.0,
            broadcast_interval: 0.0,
        }
    }
}

impl UNavLinkCustomComponent {
    /// Enable or disable traversal of this smart link at runtime.
    pub fn set_enabled(&mut self, enabled: bool) {
        self.link_enabled = enabled;
    }

    /// Return the active area class depending on `self.link_enabled`.
    pub fn active_area_class(&self) -> &str {
        if self.link_enabled {
            &self.enabled_area_class
        } else {
            &self.disabled_area_class
        }
    }

    /// Export optional obstacle box modifier around `origin` into `composite`.
    pub fn export_obstacle(&self, origin: FVector, composite: &mut FCompositeNavModifier) {
        if self.create_box_obstacle {
            let e = self.obstacle_extent;
            composite.add_area(FAreaNavModifier {
                bounds: FNavBox::new(
                    [origin[0] - e[0], origin[1] - e[1], origin[2] - e[2]],
                    [origin[0] + e[0], origin[1] + e[1], origin[2] + e[2]],
                ),
                area_class_name: self.obstacle_area_class.clone(),
                replace_area_class_name: None,
                include_agent_height: false,
            });
        }
    }
}

impl INavLinkCustomInterface for UNavLinkCustomComponent {
    /// Return this smart link's globally unique link ID.
    fn get_link_id(&self) -> u64 {
        self.custom_link_id
    }

    /// Update this smart link's globally unique link ID.
    fn update_link_id(&mut self, new_unique_id: u64) {
        self.custom_link_id = new_unique_id;
    }

    /// Return true when this smart link is enabled for pathfinding.
    fn is_link_pathfinding_allowed(&self, _querier_id: u64) -> bool {
        self.link_enabled
    }

    /// Return relative start and end link endpoints.
    fn get_link_endpoints(&self) -> (FVector, FVector) {
        (self.link_relative_start, self.link_relative_end)
    }
}
