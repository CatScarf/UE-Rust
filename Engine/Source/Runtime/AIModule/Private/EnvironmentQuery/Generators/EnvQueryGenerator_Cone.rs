use crate::env_query_generator::IEnvQueryGenerator;
use crate::env_query_generator_projected_points::UEnvQueryGenerator_ProjectedPoints;
use crate::env_query_types::{FEnvQueryContextData, FEnvQueryItem};

/// Forward cone point generator matching UE 6 UEnvQueryGenerator_Cone.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UEnvQueryGenerator_Cone {
    pub base: UEnvQueryGenerator_ProjectedPoints,
    pub aligned_points_distance: f32,
    pub cone_degrees: f32,
    pub angle_step: f32,
    pub range: f32,
    pub include_context_location: bool,
}

impl Default for UEnvQueryGenerator_Cone {
    /// Initialize UE 6 cone defaults (100 cm spacing, 90 deg cone, 10 deg step, 1000 cm range).
    fn default() -> Self {
        Self {
            base: UEnvQueryGenerator_ProjectedPoints::default(),
            aligned_points_distance: 100.0,
            cone_degrees: 90.0,
            angle_step: 10.0,
            range: 1000.0,
            include_context_location: false,
        }
    }
}

impl IEnvQueryGenerator for UEnvQueryGenerator_Cone {
    /// Generate points sweeping `[-cone_degrees, +cone_degrees]` in steps of `angle_step`.
    fn generate_items(&self, context: &FEnvQueryContextData, out_items: &mut Vec<FEnvQueryItem>) {
        let cone_deg = self.cone_degrees.abs().clamp(0.0, 359.0);
        if cone_deg <= 0.0 || self.aligned_points_distance <= 1e-4 {
            return;
        }
        let step_deg = self.angle_step.clamp(1.0, 359.0);
        let max_points_per_angle =
            (self.range.max(0.0) / self.aligned_points_distance).floor() as usize;

        for (idx, &origin) in context.locations.iter().enumerate() {
            let yaw_rad = context
                .rotations
                .get(idx)
                .map(|r| r[1].to_radians())
                .unwrap_or(0.0);
            if self.include_context_location {
                out_items.push(FEnvQueryItem::from_location(origin));
            }
            let mut angle = -cone_deg;
            while angle <= cone_deg + 1e-3 {
                let rad = yaw_rad + (angle as f64).to_radians();
                let dir_x = rad.cos();
                let dir_y = rad.sin();
                for p in 1..=max_points_per_angle {
                    let dist = (p as f64) * (self.aligned_points_distance as f64);
                    out_items.push(FEnvQueryItem::from_location([
                        origin[0] + dir_x * dist,
                        origin[1] + dir_y * dist,
                        origin[2],
                    ]));
                }
                angle += step_deg;
            }
        }
    }
}
