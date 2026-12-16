use crate::nav_modifier_component::UNavModifierComponent;
use crate::navigation_system_types::{FAreaNavModifier, FCompositeNavModifier, FNavBox};
use ue_core::transform::FVector;

/// Subdivides a 3D spline into tube/box area modifiers matching UE 6 USplineNavModifierComponent.
#[derive(Debug, Clone, PartialEq)]
pub struct USplineNavModifierComponent {
    pub base: UNavModifierComponent,
    pub stroke_width: f64,
    pub stroke_height: f64,
    pub subdivision_lod: u32,
    pub spline_samples: Vec<FVector>,
}

impl Default for USplineNavModifierComponent {
    /// Construct a spline modifier component with UE 6 default stroke width `500` and height `200`.
    fn default() -> Self {
        Self {
            base: UNavModifierComponent::default(),
            stroke_width: 500.0,
            stroke_height: 200.0,
            subdivision_lod: 1,
            spline_samples: Vec::new(),
        }
    }
}

impl USplineNavModifierComponent {
    /// Emit per-segment area modifiers along `self.spline_samples` into `composite`.
    pub fn update_navigation_with_component_data(&self, composite: &mut FCompositeNavModifier) {
        let hw = 0.5 * self.stroke_width;
        let hh = 0.5 * self.stroke_height;
        for pair in self.spline_samples.windows(2) {
            let mut b = FNavBox::default();
            for p in pair {
                b.contain_point([p[0] - hw, p[1] - hw, p[2] - hh]);
                b.contain_point([p[0] + hw, p[1] + hw, p[2] + hh]);
            }
            composite.add_area(FAreaNavModifier {
                bounds: b,
                area_class_name: self.base.area_class_name.clone(),
                replace_area_class_name: self.base.area_class_to_replace.clone(),
                include_agent_height: self.base.include_agent_height,
            });
        }
    }
}
