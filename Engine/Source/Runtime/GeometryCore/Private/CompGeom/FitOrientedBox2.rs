use crate::convex_hull2::FConvexHull2d;
use crate::math_util::FMathd;

/// 2D oriented bounding box matching UE 6 FOrientedBox2d.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FOrientedBox2d {
    pub center: [f64; 2],
    pub axis_x: [f64; 2],
    pub axis_y: [f64; 2],
    pub extents: [f64; 2],
}

impl Default for FOrientedBox2d {
    /// Initialize with origin center, canonical axes, and zero extents.
    fn default() -> Self {
        Self {
            center: [0.0; 2],
            axis_x: [1.0, 0.0],
            axis_y: [0.0, 1.0],
            extents: [0.0; 2],
        }
    }
}

impl FOrientedBox2d {
    /// Return the area `4 * ex * ey` of this 2D oriented box.
    pub fn area(&self) -> f64 {
        4.0 * self.extents[0] * self.extents[1]
    }
}

/// Fit the minimum-area 2D oriented bounding box enclosing `points` by testing every convex hull edge orientation.
pub fn fit_oriented_box_2d(points: &[[f64; 2]]) -> FOrientedBox2d {
    if points.is_empty() {
        return FOrientedBox2d::default();
    }
    let mut hull = FConvexHull2d::default();
    let hull_pts: Vec<[f64; 2]> = if hull.solve(points) {
        hull.hull_indices.iter().map(|&i| points[i]).collect()
    } else {
        points.to_vec()
    };
    let n = hull_pts.len();
    let mut best = FOrientedBox2d::default();
    let mut best_area = f64::MAX;
    for i in 0..n {
        let e = FMathd::sub2(hull_pts[(i + 1) % n], hull_pts[i]);
        let len = FMathd::len_sq2(e).sqrt();
        if len <= FMathd::ZERO_TOLERANCE {
            continue;
        }
        let ax = [e[0] / len, e[1] / len];
        let ay = [-ax[1], ax[0]];
        let (mut min_x, mut max_x) = (f64::MAX, f64::MIN);
        let (mut min_y, mut max_y) = (f64::MAX, f64::MIN);
        for &p in &hull_pts {
            let px = FMathd::dot2(p, ax);
            let py = FMathd::dot2(p, ay);
            min_x = min_x.min(px);
            max_x = max_x.max(px);
            min_y = min_y.min(py);
            max_y = max_y.max(py);
        }
        let ex = 0.5 * (max_x - min_x);
        let ey = 0.5 * (max_y - min_y);
        let area = 4.0 * ex * ey;
        if area < best_area {
            best_area = area;
            let cx = 0.5 * (min_x + max_x);
            let cy = 0.5 * (min_y + max_y);
            best = FOrientedBox2d {
                center: [ax[0] * cx + ay[0] * cy, ax[1] * cx + ay[1] * cy],
                axis_x: ax,
                axis_y: ay,
                extents: [ex, ey],
            };
        }
    }
    best
}
