use crate::nav_areas_nav_area::UNavArea;

/// High-cost obstacle avoidance area matching UE 6 UNavArea_Obstacle.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UNavArea_Obstacle {
    pub base: UNavArea,
}

impl Default for UNavArea_Obstacle {
    /// Construct obstacle area (`default_cost = 100000.0`, brown-red draw color).
    fn default() -> Self {
        Self {
            base: UNavArea {
                class_name: "NavArea_Obstacle".to_string(),
                default_cost: 100_000.0,
                fixed_area_entering_cost: 0.0,
                draw_color: [127, 51, 0, 255],
                area_flags: 1,
                ..UNavArea::default()
            },
        }
    }
}
