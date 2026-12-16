use crate::env_query_generator::IEnvQueryGenerator;
use crate::env_query_generator_projected_points::UEnvQueryGenerator_ProjectedPoints;
use crate::env_query_types::{FEnvQueryContextData, FEnvQueryItem};

/// Circle point spacing mode matching UE 6 EPointOnCircleSpacingMethod.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EPointOnCircleSpacingMethod {
    #[default]
    BySpaceBetween = 0,
    ByNumberOfPoints = 1,
}

/// Circle/arc point generator matching UE 6 UEnvQueryGenerator_OnCircle.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UEnvQueryGenerator_OnCircle {
    pub base: UEnvQueryGenerator_ProjectedPoints,
    pub circle_radius: f32,
    pub space_between: f32,
    pub number_of_points: i32,
    pub spacing_method: EPointOnCircleSpacingMethod,
    pub arc_angle_deg: f32,
    pub angle_radians_offset: f32,
    pub define_arc: bool,
}

impl Default for UEnvQueryGenerator_OnCircle {
    /// Initialize circle generator matching UE 6 defaults (radius 1000, spacing 50, 8 points, 360 deg).
    fn default() -> Self {
        Self {
            base: UEnvQueryGenerator_ProjectedPoints::default(),
            circle_radius: 1000.0,
            space_between: 50.0,
            number_of_points: 8,
            spacing_method: EPointOnCircleSpacingMethod::BySpaceBetween,
            arc_angle_deg: 360.0,
            angle_radians_offset: 0.0,
            define_arc: false,
        }
    }
}

impl IEnvQueryGenerator for UEnvQueryGenerator_OnCircle {
    /// Generate evenly spaced points along a circle or arc around each context origin.
    fn generate_items(&self, context: &FEnvQueryContextData, out_items: &mut Vec<FEnvQueryItem>) {
        if self.circle_radius <= 0.0 {
            return;
        }
        let arc_deg = self.arc_angle_deg.clamp(1.0, 360.0);
        let circumference = 2.0 * std::f32::consts::PI * self.circle_radius;
        let arc_length = circumference * (arc_deg / 360.0);
        let steps = match self.spacing_method {
            EPointOnCircleSpacingMethod::BySpaceBetween => {
                if self.space_between <= 1e-4 {
                    1
                } else {
                    (arc_length / self.space_between).ceil().max(1.0) as usize
                }
            }
            EPointOnCircleSpacingMethod::ByNumberOfPoints => self.number_of_points.max(1) as usize,
        };
        let angle_step = (arc_deg.to_radians()) / (steps as f32);
        let start_angle = self.angle_radians_offset - 0.5 * arc_deg.to_radians();
        for &center in &context.locations {
            for i in 0..steps {
                let theta = (start_angle + angle_step * (i as f32)) as f64;
                let loc = [
                    center[0] + (self.circle_radius as f64) * theta.cos(),
                    center[1] + (self.circle_radius as f64) * theta.sin(),
                    center[2],
                ];
                out_items.push(FEnvQueryItem::from_location(loc));
            }
        }
    }
}
