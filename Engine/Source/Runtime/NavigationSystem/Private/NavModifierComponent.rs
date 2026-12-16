use crate::nav_relevant_component::UNavRelevantComponent;
use crate::navigation_system_types::{FAreaNavModifier, FCompositeNavModifier, FNavBox};
use ue_core::transform::FVector;

/// Component applying an area override across its owner's bounds matching UE 6 UNavModifierComponent.
#[derive(Debug, Clone, PartialEq)]
pub struct UNavModifierComponent {
    pub base: UNavRelevantComponent,
    pub area_class_name: String,
    pub area_class_to_replace: Option<String>,
    pub failsafe_extent: FVector,
    pub include_agent_height: bool,
    pub component_bounds: Vec<FNavBox>,
}

impl Default for UNavModifierComponent {
    /// Construct a modifier component defaulting to `"NavArea_Null"` and extent `(100, 100, 100)`.
    fn default() -> Self {
        Self {
            base: UNavRelevantComponent {
                navigation_relevancy_enabled: true,
                ..UNavRelevantComponent::default()
            },
            area_class_name: "NavArea_Null".to_string(),
            area_class_to_replace: None,
            failsafe_extent: [100.0, 100.0, 100.0],
            include_agent_height: true,
            component_bounds: Vec::new(),
        }
    }
}

impl UNavModifierComponent {
    /// Update the navigation area class applied by this modifier.
    pub fn set_area_class(&mut self, area_class: impl Into<String>) {
        self.area_class_name = area_class.into();
    }

    /// Export area modifiers for every cached component bound (or failsafe box around `origin`) into `composite`.
    pub fn get_navigation_data(&self, origin: FVector, composite: &mut FCompositeNavModifier) {
        if self.component_bounds.is_empty() {
            let e = self.failsafe_extent;
            let fallback = FNavBox::new(
                [origin[0] - e[0], origin[1] - e[1], origin[2] - e[2]],
                [origin[0] + e[0], origin[1] + e[1], origin[2] + e[2]],
            );
            composite.add_area(FAreaNavModifier {
                bounds: fallback,
                area_class_name: self.area_class_name.clone(),
                replace_area_class_name: self.area_class_to_replace.clone(),
                include_agent_height: self.include_agent_height,
            });
            return;
        }
        for &b in &self.component_bounds {
            composite.add_area(FAreaNavModifier {
                bounds: b,
                area_class_name: self.area_class_name.clone(),
                replace_area_class_name: self.area_class_to_replace.clone(),
                include_agent_height: self.include_agent_height,
            });
        }
    }
}
