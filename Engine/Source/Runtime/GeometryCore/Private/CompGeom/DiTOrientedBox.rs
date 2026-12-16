use crate::math_util::{FAxisAlignedBox3d, FMathd};
use crate::oriented_box_types::{FFrame3d, FOrientedBox3d};

/// DiTO-14 extremal directions (3 axes + 4 space diagonals) matching UE 6 ComputeOrientedBBox.
const DITO14_AXES: [[f64; 3]; 7] = [
    [1.0, 0.0, 0.0],
    [0.0, 1.0, 0.0],
    [0.0, 0.0, 1.0],
    [
        0.577_350_269_189_625_8,
        0.577_350_269_189_625_8,
        0.577_350_269_189_625_8,
    ],
    [
        -0.577_350_269_189_625_8,
        0.577_350_269_189_625_8,
        0.577_350_269_189_625_8,
    ],
    [
        0.577_350_269_189_625_8,
        -0.577_350_269_189_625_8,
        0.577_350_269_189_625_8,
    ],
    [
        0.577_350_269_189_625_8,
        0.577_350_269_189_625_8,
        -0.577_350_269_189_625_8,
    ],
];

/// Compute a tight oriented bounding box via DiTO-14 extremal tetrahedral basis search matching UE 6 DiTOrientedBox.
pub fn compute_oriented_bbox(points: &[[f64; 3]]) -> FOrientedBox3d {
    if points.is_empty() {
        return FOrientedBox3d::default();
    }
    let mut aabb = FAxisAlignedBox3d::empty();
    for &p in points {
        aabb.contain(p);
    }
    let mut best = FOrientedBox3d::from_aabb(&aabb);
    let mut best_vol = best.volume();

    let mut extremal: Vec<[f64; 3]> = Vec::with_capacity(14);
    for &dir in &DITO14_AXES {
        let mut min_p = points[0];
        let mut max_p = points[0];
        let mut min_d = f64::MAX;
        let mut max_d = f64::MIN;
        for &p in points {
            let d = FMathd::dot3(p, dir);
            if d < min_d {
                min_d = d;
                min_p = p;
            }
            if d > max_d {
                max_d = d;
                max_p = p;
            }
        }
        extremal.push(min_p);
        extremal.push(max_p);
    }

    let mut p0 = extremal[0];
    let mut p1 = extremal[1];
    let mut max_pair_d2 = -1.0;
    for i in 0..extremal.len() {
        for j in (i + 1)..extremal.len() {
            let d2 = FMathd::dist_sq3(extremal[i], extremal[j]);
            if d2 > max_pair_d2 {
                max_pair_d2 = d2;
                p0 = extremal[i];
                p1 = extremal[j];
            }
        }
    }
    if max_pair_d2 > 1.0e-12 {
        let e0 = FMathd::normalized3(FMathd::sub3(p1, p0));
        let mut p2 = p0;
        let mut max_tri_a2 = -1.0;
        for &q in &extremal {
            let c = FMathd::cross3(e0, FMathd::sub3(q, p0));
            let a2 = FMathd::len_sq3(c);
            if a2 > max_tri_a2 {
                max_tri_a2 = a2;
                p2 = q;
            }
        }
        if max_tri_a2 > 1.0e-12 {
            let normal = FMathd::normalized3(FMathd::cross3(e0, FMathd::sub3(p2, p0)));
            let edges = [
                FMathd::normalized3(FMathd::sub3(p1, p0)),
                FMathd::normalized3(FMathd::sub3(p2, p0)),
                FMathd::normalized3(FMathd::sub3(p2, p1)),
            ];
            for e in edges {
                let b = FMathd::normalized3(FMathd::cross3(normal, e));
                let candidate = fit_box_along_axes(points, e, b, normal);
                let vol = candidate.volume();
                if vol < best_vol {
                    best_vol = vol;
                    best = candidate;
                }
            }
        }
    }
    best
}

/// Fit the tightest FOrientedBox3d enclosing `points` along orthonormal axes `(ax, ay, az)`.
pub fn fit_box_along_axes(
    points: &[[f64; 3]],
    ax: [f64; 3],
    ay: [f64; 3],
    az: [f64; 3],
) -> FOrientedBox3d {
    let mut min_l = [f64::MAX; 3];
    let mut max_l = [f64::MIN; 3];
    for &p in points {
        let lx = FMathd::dot3(p, ax);
        let ly = FMathd::dot3(p, ay);
        let lz = FMathd::dot3(p, az);
        min_l[0] = min_l[0].min(lx);
        max_l[0] = max_l[0].max(lx);
        min_l[1] = min_l[1].min(ly);
        max_l[1] = max_l[1].max(ly);
        min_l[2] = min_l[2].min(lz);
        max_l[2] = max_l[2].max(lz);
    }
    let center_l = [
        0.5 * (min_l[0] + max_l[0]),
        0.5 * (min_l[1] + max_l[1]),
        0.5 * (min_l[2] + max_l[2]),
    ];
    let extents = [
        0.5 * (max_l[0] - min_l[0]),
        0.5 * (max_l[1] - min_l[1]),
        0.5 * (max_l[2] - min_l[2]),
    ];
    let origin = FMathd::add3(
        FMathd::add3(
            FMathd::scale3(ax, center_l[0]),
            FMathd::scale3(ay, center_l[1]),
        ),
        FMathd::scale3(az, center_l[2]),
    );
    FOrientedBox3d {
        frame: FFrame3d {
            origin,
            axis_x: ax,
            axis_y: ay,
            axis_z: az,
        },
        extents,
    }
}
