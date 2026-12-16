use crate::env_query_generator::IEnvQueryGenerator;
use crate::env_query_generator_projected_points::UEnvQueryGenerator_ProjectedPoints;
use crate::env_query_types::{FEnvQueryContextData, FEnvQueryItem};

/// Concentric ring (donut) generator matching UE 6 UEnvQueryGenerator_Donut.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UEnvQueryGenerator_Donut {
    pub base: UEnvQueryGenerator_ProjectedPoints,
    pub inner_radius: f32,
    pub outer_radius: f32,
    pub number_of_rings: i32,
    pub points_per_ring: i32,
    pub arc_angle_deg: f32,
    pub use_spiral_pattern: bool,
}

impl Default for UEnvQueryGenerator_Donut {
    /// Initialize UE 6 donut generator defaults (300..1000 cm, 3 rings, 8 points per ring).
    fn default() -> Self {
        Self {
            base: UEnvQueryGenerator_ProjectedPoints::default(),
            inner_radius: 300.0,
            outer_radius: 1000.0,
            number_of_rings: 3,
            points_per_ring: 8,
            arc_angle_deg: 360.0,
            use_spiral_pattern: false,
        }
    }
}

impl IEnvQueryGenerator for UEnvQueryGenerator_Donut {
    /// Generate concentric rings (with optional half-step spiral stagger) around context locations.
    fn generate_items(&self, context: &FEnvQueryContextData, out_items: &mut Vec<FEnvQueryItem>) {
        let rings = self.number_of_rings.max(1) as usize;
        let pts = self.points_per_ring.max(1) as usize;
        let arc_rad = self.arc_angle_deg.clamp(1.0, 360.0).to_radians();
        let angle_step = arc_rad / (pts as f32);
        let radius_delta = if rings > 1 {
            (self.outer_radius - self.inner_radius) / ((rings - 1) as f32)
        } else {
            0.0
        };
        for &center in &context.locations {
            for r in 0..rings {
                let radius = (self.inner_radius + radius_delta * (r as f32)) as f64;
                let spiral_offset = if self.use_spiral_pattern && (r % 2 == 1) {
                    0.5 * angle_step
                } else {
                    0.0
                };
                for p in 0..pts {
                    let theta = (spiral_offset + angle_step * (p as f32)) as f64;
                    let loc = [
                        center[0] + radius * theta.cos(),
                        center[1] + radius * theta.sin(),
                        center[2],
                    ];
                    out_items.push(FEnvQueryItem::from_location(loc));
                }
            }
        }
    }
}
