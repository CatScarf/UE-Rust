use crate::math_util::FMathd;

/// Bounding plane `dot(normal, x) <= offset` used in k-DOP fitting matching UE 6 FitKDOP3.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FKDOPPlane3d {
    pub normal: [f64; 3],
    pub offset: f64,
}

/// Fit k-DOP half-space planes enclosing `points` along each unit direction in `plane_directions`.
pub fn fit_kdop_planes_3d(
    plane_directions: &[[f64; 3]],
    points: &[[f64; 3]],
    inflate: f64,
) -> Vec<FKDOPPlane3d> {
    if points.is_empty() {
        return Vec::new();
    }
    let mut planes = Vec::with_capacity(plane_directions.len());
    for &dir in plane_directions {
        let n = FMathd::normalized3(dir);
        if FMathd::len_sq3(n) <= FMathd::ZERO_TOLERANCE {
            continue;
        }
        let mut max_d = f64::MIN;
        for &p in points {
            max_d = max_d.max(FMathd::dot3(p, n));
        }
        planes.push(FKDOPPlane3d {
            normal: n,
            offset: max_d + inflate,
        });
    }
    planes
}

/// Compute vertices of the convex polytope defined by k-DOP planes by intersecting triples of planes.
pub fn fit_kdop_vertices_3d(
    plane_directions: &[[f64; 3]],
    points: &[[f64; 3]],
    epsilon: f64,
    vertex_snap_distance: f64,
    inflate: f64,
) -> (Vec<[f64; 3]>, Vec<FKDOPPlane3d>) {
    let planes = fit_kdop_planes_3d(plane_directions, points, inflate);
    let m = planes.len();
    let mut verts: Vec<[f64; 3]> = Vec::new();
    let snap_sq = vertex_snap_distance * vertex_snap_distance;
    for i in 0..m {
        for j in (i + 1)..m {
            for k in (j + 1)..m {
                if let Some(p) = intersect_three_planes(&planes[i], &planes[j], &planes[k]) {
                    let inside = planes
                        .iter()
                        .all(|pl| FMathd::dot3(pl.normal, p) <= pl.offset + epsilon);
                    if inside && !verts.iter().any(|&v| FMathd::dist_sq3(v, p) <= snap_sq) {
                        verts.push(p);
                    }
                }
            }
        }
    }
    (verts, planes)
}

/// Intersect three planes via Cramer's rule, returning `None` if parallel/degenerate.
fn intersect_three_planes(
    a: &FKDOPPlane3d,
    b: &FKDOPPlane3d,
    c: &FKDOPPlane3d,
) -> Option<[f64; 3]> {
    let n2_x_n3 = FMathd::cross3(b.normal, c.normal);
    let det = FMathd::dot3(a.normal, n2_x_n3);
    if det.abs() <= 1.0e-10 {
        return None;
    }
    let n3_x_n1 = FMathd::cross3(c.normal, a.normal);
    let n1_x_n2 = FMathd::cross3(a.normal, b.normal);
    let num = FMathd::add3(
        FMathd::add3(
            FMathd::scale3(n2_x_n3, a.offset),
            FMathd::scale3(n3_x_n1, b.offset),
        ),
        FMathd::scale3(n1_x_n2, c.offset),
    );
    Some(FMathd::scale3(num, 1.0 / det))
}
