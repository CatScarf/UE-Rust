use crate::navigation_system_types::{FAreaNavModifier, FCompositeNavModifier, FNavBox};

/// Volume actor overriding navmesh area type inside its brush bounds matching UE 6 ANavModifierVolume.
#[derive(Debug, Clone, PartialEq)]
pub struct ANavModifierVolume {
    pub bounds: FNavBox,
    pub area_class_name: String,
    pub mask_fill_collision_underneath_for_navmesh: bool,
}

impl Default for ANavModifierVolume {
    /// Construct a modifier volume defaulting to `"NavArea_Null"`.
    fn default() -> Self {
        Self {
            bounds: FNavBox::default(),
            area_class_name: "NavArea_Null".to_string(),
            mask_fill_collision_underneath_for_navmesh: false,
        }
    }
}

impl ANavModifierVolume {
    /// Change the volume's navigation area class.
    pub fn set_area_class(&mut self, area_class: impl Into<String>) {
        self.area_class_name = area_class.into();
    }

    /// Export this volume's area modifier into `composite` when bounds are valid.
    pub fn get_navigation_data(&self, composite: &mut FCompositeNavModifier) {
        if self.bounds.is_valid {
            composite.add_area(FAreaNavModifier {
                bounds: self.bounds,
                area_class_name: self.area_class_name.clone(),
                replace_area_class_name: None,
                include_agent_height: false,
            });
        }
    }
}
