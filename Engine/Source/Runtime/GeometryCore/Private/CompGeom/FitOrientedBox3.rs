use crate::convex_hull3::FConvexHull3d;
use crate::di_t_oriented_box::{compute_oriented_bbox, fit_box_along_axes};
use crate::fit_oriented_box2::fit_oriented_box_2d;
use crate::math_util::FMathd;
use crate::oriented_box_types::FOrientedBox3d;

/// Fit a minimum-volume 3D oriented bounding box over `points` using convex hull face projections + 2D OBB matching UE 6 FitOrientedBox3.
pub fn fit_oriented_box_3d(points: &[[f64; 3]]) -> FOrientedBox3d {
    if points.is_empty() {
        return FOrientedBox3d::default();
    }
    let mut best = compute_oriented_bbox(points);
    let mut best_vol = best.volume();
    let mut hull = FConvexHull3d::default();
    if !hull.solve(points) {
        return best;
    }
    for tri in &hull.triangles {
        let a = points[tri.a as usize];
        let b = points[tri.b as usize];
        let c = points[tri.c as usize];
        let az = FMathd::triangle_normal(a, b, c);
        if FMathd::len_sq3(az) <= FMathd::ZERO_TOLERANCE {
            continue;
        }
        let (u, v) = FMathd::make_perp_vectors(az);
        let proj: Vec<[f64; 2]> = points
            .iter()
            .map(|&p| [FMathd::dot3(p, u), FMathd::dot3(p, v)])
            .collect();
        let obb2 = fit_oriented_box_2d(&proj);
        let ax = FMathd::normalized3(FMathd::add3(
            FMathd::scale3(u, obb2.axis_x[0]),
            FMathd::scale3(v, obb2.axis_x[1]),
        ));
        let ay = FMathd::normalized3(FMathd::cross3(az, ax));
        let candidate = fit_box_along_axes(points, ax, ay, az);
        let vol = candidate.volume();
        if vol < best_vol {
            best_vol = vol;
            best = candidate;
        }
    }
    best
}
