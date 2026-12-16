use crate::nav_areas_nav_area_meta::UNavAreaMeta;

/// Agent-indexed meta area selector matching UE 6 UNavAreaMeta_SwitchByAgent.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UNavAreaMeta_SwitchByAgent {
    pub base: UNavAreaMeta,
    pub agent_areas: [String; 16],
}

impl Default for UNavAreaMeta_SwitchByAgent {
    /// Construct a 16-slot agent switch meta area defaulting every slot to `"NavArea_Default"`.
    fn default() -> Self {
        Self {
            base: UNavAreaMeta::default(),
            agent_areas: std::array::from_fn(|_| "NavArea_Default".to_string()),
        }
    }
}

impl UNavAreaMeta_SwitchByAgent {
    /// Resolve the concrete area class name configured for `agent_index` (`0..16`).
    pub fn pick_area_class(&self, agent_index: usize) -> &str {
        self.agent_areas
            .get(agent_index)
            .map_or("NavArea_Default", String::as_str)
    }

    /// Assign `area_class` to agent slot `agent_index` (`0..16`).
    pub fn set_agent_area(&mut self, agent_index: usize, area_class: impl Into<String>) {
        if let Some(slot) = self.agent_areas.get_mut(agent_index) {
            *slot = area_class.into();
        }
    }
}
