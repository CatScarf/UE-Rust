use crate::env_query_types::FEnvTraceData;
use ue_core::transform::FVector;

/// EQS navigation/geometry projection and trace helper routines matching UE 6 EnvQueryTraceHelpers.
pub struct FEnvQueryTraceHelpers;

impl FEnvQueryTraceHelpers {
    /// Apply vertical projection offset from `trace_data` to `point`.
    pub fn apply_post_projection_offset(point: FVector, trace_data: &FEnvTraceData) -> FVector {
        [
            point[0],
            point[1],
            point[2] + trace_data.post_projection_vertical_offset as f64,
        ]
    }

    /// Project points using a caller-supplied projection predicate, optionally discarding misses.
    pub fn project_and_filter_points<F>(
        points: &mut Vec<FVector>,
        trace_data: &FEnvTraceData,
        discard_failed: bool,
        mut projector: F,
    ) where
        F: FnMut(FVector, f32, f32) -> Option<FVector>,
    {
        let mut kept = Vec::with_capacity(points.len());
        for pt in points.drain(..) {
            match projector(pt, trace_data.project_down, trace_data.project_up) {
                Some(projected) => {
                    kept.push(Self::apply_post_projection_offset(projected, trace_data))
                }
                None if !discard_failed => kept.push(pt),
                None => {}
            }
        }
        *points = kept;
    }
}
