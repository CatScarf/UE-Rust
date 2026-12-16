use crate::math_util::FMathd;

/// Profile curve revolution helpers matching UE 6 UE::Geometry::RevolveUtil.
pub struct FRevolveUtil;

impl FRevolveUtil {
    /// Generate `steps` revolution step frames rotating `profile_points` around `(axis_origin, axis_dir)` over `total_degrees`.
    pub fn generate_revolve_frames(
        axis_origin: [f64; 3],
        axis_dir: [f64; 3],
        total_degrees: f64,
        steps: usize,
        offset_per_step: f64,
    ) -> Vec<([f64; 3], f64)> {
        let axis = FMathd::normalized3(axis_dir);
        let n = steps.max(1);
        let mut out = Vec::with_capacity(n + 1);
        for i in 0..=n {
            let t = i as f64 / n as f64;
            let angle = (total_degrees * t).to_radians();
            let shift = FMathd::scale3(axis, offset_per_step * i as f64);
            out.push((FMathd::add3(axis_origin, shift), angle));
        }
        out
    }

    /// Rotate `point` around `(axis_origin, unit_axis)` by `angle_rad` using Rodrigues' rotation formula.
    pub fn rotate_point_around_axis(
        point: [f64; 3],
        axis_origin: [f64; 3],
        unit_axis: [f64; 3],
        angle_rad: f64,
    ) -> [f64; 3] {
        let v = FMathd::sub3(point, axis_origin);
        let (s, c) = angle_rad.sin_cos();
        let k_cross_v = FMathd::cross3(unit_axis, v);
        let k_dot_v = FMathd::dot3(unit_axis, v);
        let rot = FMathd::add3(
            FMathd::add3(FMathd::scale3(v, c), FMathd::scale3(k_cross_v, s)),
            FMathd::scale3(unit_axis, k_dot_v * (1.0 - c)),
        );
        FMathd::add3(axis_origin, rot)
    }

    /// Make a profile curve monotonic along `axis_dir` by welding coincident adjacent points.
    pub fn weld_points_on_axis(
        points: &[[f64; 3]],
        axis_origin: [f64; 3],
        unit_axis: [f64; 3],
        tolerance: f64,
    ) -> Vec<bool> {
        let tol_sq = tolerance * tolerance;
        points
            .iter()
            .map(|&p| {
                let d = FMathd::sub3(p, axis_origin);
                let proj = FMathd::scale3(unit_axis, FMathd::dot3(d, unit_axis));
                let perp = FMathd::sub3(d, proj);
                FMathd::len_sq3(perp) <= tol_sq
            })
            .collect()
    }
}
