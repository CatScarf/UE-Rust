use crate::nav_areas_nav_area::UNavArea;

/// Unwalkable low-ceiling area matching UE 6 UNavArea_LowHeight.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UNavArea_LowHeight {
    pub base: UNavArea,
}

impl Default for UNavArea_LowHeight {
    /// Construct low-height unwalkable area (`area_flags = 0`, cyan draw color).
    fn default() -> Self {
        Self {
            base: UNavArea {
                class_name: "NavArea_LowHeight".to_string(),
                default_cost: f32::MAX,
                fixed_area_entering_cost: 0.0,
                draw_color: [0, 0, 128, 255],
                area_flags: 0,
                ..UNavArea::default()
            },
        }
    }
}
