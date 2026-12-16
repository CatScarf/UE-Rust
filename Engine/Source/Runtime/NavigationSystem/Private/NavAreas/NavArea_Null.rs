use crate::nav_areas_nav_area::UNavArea;

/// Explicitly unwalkable null navigation area matching UE 6 UNavArea_Null.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UNavArea_Null {
    pub base: UNavArea,
}

impl Default for UNavArea_Null {
    /// Construct unwalkable null area (`area_flags = 0`, `default_cost = f32::MAX`).
    fn default() -> Self {
        Self {
            base: UNavArea {
                class_name: "NavArea_Null".to_string(),
                default_cost: f32::MAX,
                fixed_area_entering_cost: 0.0,
                draw_color: [38, 38, 38, 255],
                area_flags: 0,
                ..UNavArea::default()
            },
        }
    }
}
