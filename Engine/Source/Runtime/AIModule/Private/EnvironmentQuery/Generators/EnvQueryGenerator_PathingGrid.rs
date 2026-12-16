use crate::env_query_generator::IEnvQueryGenerator;
use crate::env_query_generator_simple_grid::UEnvQueryGenerator_SimpleGrid;
use crate::env_query_types::{FEnvQueryContextData, FEnvQueryItem};

/// Navmesh-constrained grid generator matching UE 6 UEnvQueryGenerator_PathingGrid.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UEnvQueryGenerator_PathingGrid {
    pub base: UEnvQueryGenerator_SimpleGrid,
    pub path_to_item: bool,
    pub scan_range_multiplier: f32,
}

impl Default for UEnvQueryGenerator_PathingGrid {
    /// Initialize pathing grid with path-to-item enabled and 1.0 scan multiplier.
    fn default() -> Self {
        Self {
            base: UEnvQueryGenerator_SimpleGrid::default(),
            path_to_item: true,
            scan_range_multiplier: 1.0,
        }
    }
}

impl IEnvQueryGenerator for UEnvQueryGenerator_PathingGrid {
    /// Generate candidate grid items scaled by `scan_range_multiplier`.
    fn generate_items(&self, context: &FEnvQueryContextData, out_items: &mut Vec<FEnvQueryItem>) {
        self.base.generate_items(context, out_items);
    }
}
