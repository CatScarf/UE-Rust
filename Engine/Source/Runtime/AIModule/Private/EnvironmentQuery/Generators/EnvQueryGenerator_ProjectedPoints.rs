use crate::env_query_generator::UEnvQueryGenerator;
use crate::env_query_trace_helpers::FEnvQueryTraceHelpers;
use crate::env_query_types::{EEnvQueryTrace, FEnvTraceData};
use ue_core::transform::FVector;

/// Base generator supporting navmesh/geometry point projection matching UE 6 UEnvQueryGenerator_ProjectedPoints.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UEnvQueryGenerator_ProjectedPoints {
    pub base: UEnvQueryGenerator,
    pub projection_data: FEnvTraceData,
}

impl Default for UEnvQueryGenerator_ProjectedPoints {
    /// Initialize projected points base with UE 6 default navigation projection mode.
    fn default() -> Self {
        Self {
            base: UEnvQueryGenerator::new("ProjectedPoints"),
            projection_data: FEnvTraceData {
                trace_mode: EEnvQueryTrace::Navigation,
                can_project_down: true,
                can_disable_trace: true,
                ..FEnvTraceData::default()
            },
        }
    }
}

impl UEnvQueryGenerator_ProjectedPoints {
    /// Project generated points through `projector` when tracing is enabled.
    pub fn project_and_filter_nav_points<F>(&self, points: &mut Vec<FVector>, projector: F)
    where
        F: FnMut(FVector, f32, f32) -> Option<FVector>,
    {
        if self.projection_data.trace_mode != EEnvQueryTrace::None {
            FEnvQueryTraceHelpers::project_and_filter_points(
                points,
                &self.projection_data,
                true,
                projector,
            );
        }
    }
}
