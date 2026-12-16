use crate::env_query_test::UEnvQueryTest;
use crate::env_query_trace_helpers::FEnvQueryTraceHelpers;
use crate::env_query_types::{EEnvTestCost, FEnvQueryItem, FEnvTraceData};
use ue_core::transform::FVector;

/// Navmesh/geometry projection EQS test matching UE 6 UEnvQueryTest_Project.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UEnvQueryTest_Project {
    pub base: UEnvQueryTest,
    pub projection_data: FEnvTraceData,
}

impl Default for UEnvQueryTest_Project {
    /// Initialize projection test at medium cost.
    fn default() -> Self {
        Self {
            base: UEnvQueryTest {
                cost: EEnvTestCost::Medium,
                work_on_float_values: false,
                ..UEnvQueryTest::default()
            },
            projection_data: FEnvTraceData::default(),
        }
    }
}

impl UEnvQueryTest_Project {
    /// Project each item location in-place and discard items that fail projection.
    pub fn run_test<F>(&self, items: &mut [FEnvQueryItem], mut projector: F)
    where
        F: FnMut(FVector, f32, f32) -> Option<FVector>,
    {
        for item in items.iter_mut() {
            if item.is_discarded {
                continue;
            }
            match projector(
                item.location,
                self.projection_data.project_down,
                self.projection_data.project_up,
            ) {
                Some(hit) => {
                    item.location = FEnvQueryTraceHelpers::apply_post_projection_offset(
                        hit,
                        &self.projection_data,
                    );
                }
                None => item.discard(),
            }
        }
    }
}
