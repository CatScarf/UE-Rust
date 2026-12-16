use crate::movie_scene_curve_channel_common::ERichCurveInterpMode;

/// Tangents and weights for a single cubic curve key matching UE 6 FMovieSceneTangentData.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FMovieSceneTangentData {
    pub arrive_tangent: f32,
    pub leave_tangent: f32,
    pub arrive_tangent_weight: f32,
    pub leave_tangent_weight: f32,
}

/// Evaluate Hermite cubic interpolation on `[0, 1]` matching UE 6 FMath::CubicInterp.
pub fn cubic_interp(p0: f64, t0: f64, p1: f64, t1: f64, alpha: f64) -> f64 {
    let a2 = alpha * alpha;
    let a3 = a2 * alpha;
    (2.0 * a3 - 3.0 * a2 + 1.0) * p0
        + (a3 - 2.0 * a2 + alpha) * t0
        + (a3 - a2) * t1
        + (-2.0 * a3 + 3.0 * a2) * p1
}

/// Compute Catmull-Rom auto tangent across three adjacent keys matching UE 6 ComputeAutoTangent.
pub fn compute_auto_tangent(
    prev_time: f64,
    prev_val: f64,
    curr_time: f64,
    curr_val: f64,
    next_time: f64,
    next_val: f64,
    tension: f64,
) -> f64 {
    let dt = next_time - prev_time;
    if dt.abs() <= 1e-9 {
        return 0.0;
    }
    let _ = (curr_time, curr_val);
    (1.0 - tension) * (next_val - prev_val) / dt
}

/// Evaluate a single segment between `(t0, v0)` and `(t1, v1)` under `interp_mode`.
#[allow(clippy::too_many_arguments)]
pub fn evaluate_curve_segment(
    t0: f64,
    v0: f64,
    leave_tangent: f64,
    t1: f64,
    v1: f64,
    arrive_tangent: f64,
    interp_mode: ERichCurveInterpMode,
    eval_time: f64,
) -> f64 {
    let span = t1 - t0;
    if span.abs() <= 1e-9 {
        return v0;
    }
    let alpha = ((eval_time - t0) / span).clamp(0.0, 1.0);
    match interp_mode {
        ERichCurveInterpMode::Constant => v0,
        ERichCurveInterpMode::Linear | ERichCurveInterpMode::None => v0 + (v1 - v0) * alpha,
        ERichCurveInterpMode::Cubic => {
            cubic_interp(v0, leave_tangent * span, v1, arrive_tangent * span, alpha)
        }
    }
}
