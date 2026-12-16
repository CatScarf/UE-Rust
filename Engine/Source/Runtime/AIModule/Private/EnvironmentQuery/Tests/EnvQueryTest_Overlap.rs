use crate::env_query_test::UEnvQueryTest;
use crate::env_query_types::FEnvQueryItem;
use ue_core::transform::FVector;

/// Overlap volume EQS test matching UE 6 UEnvQueryTest_Overlap.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UEnvQueryTest_Overlap {
    pub base: UEnvQueryTest,
    pub extent_x: f32,
    pub extent_y: f32,
    pub extent_z: f32,
    pub shape_offset: FVector,
    pub only_blocking_hits: bool,
}

impl Default for UEnvQueryTest_Overlap {
    /// Initialize overlap test with 10 cm half-extents and blocking hits only.
    fn default() -> Self {
        Self {
            base: UEnvQueryTest {
                work_on_float_values: false,
                ..UEnvQueryTest::default()
            },
            extent_x: 10.0,
            extent_y: 10.0,
            extent_z: 10.0,
            shape_offset: [0.0; 3],
            only_blocking_hits: true,
        }
    }
}

impl UEnvQueryTest_Overlap {
    /// Filter items against a caller-provided overlap predicate.
    pub fn run_test<F>(&self, items: &mut [FEnvQueryItem], mut has_overlap: F)
    where
        F: FnMut(FVector, FVector) -> bool,
    {
        let extent = [
            self.extent_x as f64,
            self.extent_y as f64,
            self.extent_z as f64,
        ];
        for item in items.iter_mut() {
            if item.is_discarded {
                continue;
            }
            let center = [
                item.location[0] + self.shape_offset[0],
                item.location[1] + self.shape_offset[1],
                item.location[2] + self.shape_offset[2],
            ];
            let hit = has_overlap(center, extent);
            if !self.base.passes_bool_filter(hit) {
                item.discard();
            }
        }
    }
}
