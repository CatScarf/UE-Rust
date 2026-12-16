use crate::navigation_system_types::FNavAgentSelector;

/// Navigation area cost, flags, and visualization definition matching UE 6 UNavArea.
#[derive(Debug, Clone, PartialEq)]
pub struct UNavArea {
    pub class_name: String,
    pub default_cost: f32,
    pub fixed_area_entering_cost: f32,
    pub draw_color: [u8; 4],
    pub supported_agents: FNavAgentSelector,
    /// Bitmask of area flags; `0` means unwalkable matching UE 6.
    pub area_flags: u16,
}

impl Default for UNavArea {
    /// Construct a base UNavArea with UE 6 defaults (`cost = 1.0`, magenta, `area_flags = 1`).
    fn default() -> Self {
        Self {
            class_name: "NavArea".to_string(),
            default_cost: 1.0,
            fixed_area_entering_cost: 0.0,
            draw_color: [255, 0, 255, 255],
            supported_agents: FNavAgentSelector::default(),
            area_flags: 1,
        }
    }
}

impl UNavArea {
    /// Initialize supported agent bits if uninitialized.
    pub fn register_area(&mut self) {
        if !self.supported_agents.initialized {
            self.supported_agents.mark_initialized();
        }
    }

    /// Copy cost, flags, and draw color from `other` (preserving `supported_agents` matching UE 6 CopyFrom).
    pub fn copy_from(&mut self, other: &Self) {
        self.default_cost = other.default_cost;
        self.fixed_area_entering_cost = other.fixed_area_entering_cost;
        self.area_flags = other.area_flags;
        self.draw_color = other.draw_color;
    }

    /// Return the RGBA debug draw color of an optional area definition, or black when `None`.
    pub fn get_color(area: Option<&Self>) -> [u8; 4] {
        area.map_or([0, 0, 0, 255], |a| a.draw_color)
    }

    /// Return true when this area is walkable (`area_flags != 0`).
    pub fn is_walkable(&self) -> bool {
        self.area_flags != 0
    }
}
