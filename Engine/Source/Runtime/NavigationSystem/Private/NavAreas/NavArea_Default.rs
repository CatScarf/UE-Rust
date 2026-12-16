use crate::nav_areas_nav_area::UNavArea;

/// Standard walkable navigation area matching UE 6 UNavArea_Default.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UNavArea_Default {
    pub base: UNavArea,
}

impl Default for UNavArea_Default {
    /// Construct the default walkable area (green tint, cost `1.0`, flags `1`).
    fn default() -> Self {
        Self {
            base: UNavArea {
                class_name: "NavArea_Default".to_string(),
                default_cost: 1.0,
                fixed_area_entering_cost: 0.0,
                draw_color: [140, 255, 0, 255],
                area_flags: 1,
                ..UNavArea::default()
            },
        }
    }
}
