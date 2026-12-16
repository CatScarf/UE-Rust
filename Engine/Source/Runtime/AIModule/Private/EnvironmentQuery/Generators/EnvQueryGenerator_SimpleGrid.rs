use crate::env_query_generator::IEnvQueryGenerator;
use crate::env_query_generator_projected_points::UEnvQueryGenerator_ProjectedPoints;
use crate::env_query_types::{FEnvQueryContextData, FEnvQueryItem};

/// Square planar grid point generator matching UE 6 UEnvQueryGenerator_SimpleGrid.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UEnvQueryGenerator_SimpleGrid {
    pub base: UEnvQueryGenerator_ProjectedPoints,
    pub grid_size: f32,
    pub space_between: f32,
}

impl Default for UEnvQueryGenerator_SimpleGrid {
    /// Initialize default 500 cm half-size grid with 100 cm spacing.
    fn default() -> Self {
        Self {
            base: UEnvQueryGenerator_ProjectedPoints::default(),
            grid_size: 500.0,
            space_between: 100.0,
        }
    }
}

impl IEnvQueryGenerator for UEnvQueryGenerator_SimpleGrid {
    /// Generate a uniform XY grid centered on each context location.
    fn generate_items(&self, context: &FEnvQueryContextData, out_items: &mut Vec<FEnvQueryItem>) {
        if self.space_between <= 1e-4 {
            return;
        }
        let item_count_half = (self.grid_size / self.space_between).floor() as i32;
        for &origin in &context.locations {
            for ix in -item_count_half..=item_count_half {
                for iy in -item_count_half..=item_count_half {
                    let loc = [
                        origin[0] + (ix as f64) * (self.space_between as f64),
                        origin[1] + (iy as f64) * (self.space_between as f64),
                        origin[2],
                    ];
                    out_items.push(FEnvQueryItem::from_location(loc));
                }
            }
        }
    }
}
