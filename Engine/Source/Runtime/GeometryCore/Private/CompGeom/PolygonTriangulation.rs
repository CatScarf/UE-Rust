use crate::exact_predicates::FExactPredicates;
use crate::index_util::FIndex3i;
use crate::math_util::FMathd;

/// Triangulate a simple 2D polygon using ear-clipping matching UE 6 PolygonTriangulation::TriangulateSimplePolygon.
pub fn triangulate_simple_polygon_2d(
    vertices: &[[f64; 2]],
    orient_as_hole_fill: bool,
) -> Vec<FIndex3i> {
    let n = vertices.len();
    if n < 3 {
        return Vec::new();
    }
    if n == 3 {
        return vec![if orient_as_hole_fill {
            FIndex3i::new(0, 2, 1)
        } else {
            FIndex3i::new(0, 1, 2)
        }];
    }
    let mut signed_area = 0.0;
    for i in 0..n {
        let a = vertices[i];
        let b = vertices[(i + 1) % n];
        signed_area += a[0] * b[1] - b[0] * a[1];
    }
    let ccw = signed_area >= 0.0;
    let mut active: Vec<usize> = (0..n).collect();
    let mut out = Vec::with_capacity(n - 2);
    let mut guard = 0usize;
    while active.len() > 3 && guard < n * n {
        guard += 1;
        let m = active.len();
        let mut clipped = false;
        for i in 0..m {
            let prev = active[(i + m - 1) % m];
            let curr = active[i];
            let next = active[(i + 1) % m];
            let orient = FExactPredicates::orient2d(vertices[prev], vertices[curr], vertices[next]);
            let is_convex = if ccw { orient > 0.0 } else { orient < 0.0 };
            if !is_convex {
                continue;
            }
            let mut contains_other = false;
            for &other in &active {
                if other == prev || other == curr || other == next {
                    continue;
                }
                if point_in_tri_2d(
                    vertices[other],
                    vertices[prev],
                    vertices[curr],
                    vertices[next],
                    ccw,
                ) {
                    contains_other = true;
                    break;
                }
            }
            if !contains_other {
                let tri = if orient_as_hole_fill {
                    FIndex3i::new(prev as i32, next as i32, curr as i32)
                } else {
                    FIndex3i::new(prev as i32, curr as i32, next as i32)
                };
                out.push(tri);
                active.remove(i);
                clipped = true;
                break;
            }
        }
        if !clipped {
            let tri = if orient_as_hole_fill {
                FIndex3i::new(active[0] as i32, active[2] as i32, active[1] as i32)
            } else {
                FIndex3i::new(active[0] as i32, active[1] as i32, active[2] as i32)
            };
            out.push(tri);
            active.remove(1);
        }
    }
    if active.len() == 3 {
        out.push(if orient_as_hole_fill {
            FIndex3i::new(active[0] as i32, active[2] as i32, active[1] as i32)
        } else {
            FIndex3i::new(active[0] as i32, active[1] as i32, active[2] as i32)
        });
    }
    out
}

/// Compute Newell plane normal, centroid, and unsigned area for a 3D polygon matching UE 6 ComputePolygonPlane.
pub fn compute_polygon_plane(vertices: &[[f64; 3]]) -> ([f64; 3], [f64; 3], f64) {
    let n = vertices.len();
    if n < 3 {
        return ([0.0, 0.0, 1.0], [0.0; 3], 0.0);
    }
    let mut centroid = [0.0; 3];
    for &p in vertices {
        centroid = FMathd::add3(centroid, p);
    }
    centroid = FMathd::scale3(centroid, 1.0 / n as f64);
    let mut normal = [0.0; 3];
    for i in 0..n {
        let a = FMathd::sub3(vertices[i], centroid);
        let b = FMathd::sub3(vertices[(i + 1) % n], centroid);
        normal = FMathd::add3(normal, FMathd::cross3(a, b));
    }
    let area = 0.5 * FMathd::len3(normal);
    (FMathd::normalized3(normal), centroid, area)
}

/// Project a 3D polygon onto its Newell plane and triangulate it via ear-clipping.
pub fn triangulate_simple_polygon_3d(
    vertices: &[[f64; 3]],
    orient_as_hole_fill: bool,
) -> Vec<FIndex3i> {
    let (normal, origin, _) = compute_polygon_plane(vertices);
    let (u, v) = FMathd::make_perp_vectors(normal);
    let pts2d: Vec<[f64; 2]> = vertices
        .iter()
        .map(|&p| {
            let d = FMathd::sub3(p, origin);
            [FMathd::dot3(d, u), FMathd::dot3(d, v)]
        })
        .collect();
    triangulate_simple_polygon_2d(&pts2d, orient_as_hole_fill)
}

/// Return true when 2D point `p` lies inside or on triangle `(a, b, c)` oriented with `ccw`.
fn point_in_tri_2d(p: [f64; 2], a: [f64; 2], b: [f64; 2], c: [f64; 2], ccw: bool) -> bool {
    let s1 = FExactPredicates::orient2d(a, b, p);
    let s2 = FExactPredicates::orient2d(b, c, p);
    let s3 = FExactPredicates::orient2d(c, a, p);
    if ccw {
        s1 >= 0.0 && s2 >= 0.0 && s3 >= 0.0
    } else {
        s1 <= 0.0 && s2 <= 0.0 && s3 <= 0.0
    }
}
