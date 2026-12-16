use ue_core::transform::FVector;

/// Output parameters from 2D Cyrus-Beck segment-polygon intersection matching UE 6 UE::AI::IntersectSegmentPoly2D.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FSegmentPolyHit2D {
    pub t_min: f64,
    pub t_max: f64,
    pub seg_min: i32,
    pub seg_max: i32,
}

/// Intersect 2D segment `(start, end)` against convex CCW polygon `poly` matching UE 6 IntersectSegmentPoly2D.
pub fn intersect_segment_poly_2d(
    start: FVector,
    end: FVector,
    poly: &[FVector],
) -> Option<FSegmentPolyHit2D> {
    let n = poly.len();
    if n < 3 {
        return None;
    }
    let mut t_min = 0.0;
    let mut t_max = 1.0;
    let mut seg_min = -1i32;
    let mut seg_max = -1i32;
    let dir = [end[0] - start[0], end[1] - start[1]];

    let mut prev = n - 1;
    for next in 0..n {
        let edge = [poly[next][0] - poly[prev][0], poly[next][1] - poly[prev][1]];
        let diff = [start[0] - poly[prev][0], start[1] - poly[prev][1]];
        if edge[0] * edge[0] + edge[1] * edge[1] < 1.0e-8 {
            prev = next;
            continue;
        }
        let num = edge[0] * diff[1] - edge[1] * diff[0];
        let den = dir[0] * edge[1] - dir[1] * edge[0];
        if den.abs() < 1.0e-8 {
            if num > 0.0 {
                return None;
            }
            prev = next;
            continue;
        }
        let t = num / den;
        if den > 0.0 {
            if t > t_min {
                t_min = t;
                seg_min = prev as i32;
                if t_min > t_max {
                    return None;
                }
            }
        } else if t < t_max {
            t_max = t;
            seg_max = prev as i32;
            if t_max < t_min {
                return None;
            }
        }
        prev = next;
    }
    Some(FSegmentPolyHit2D {
        t_min,
        t_max,
        seg_min,
        seg_max,
    })
}

/// Compute inverse bilinear coordinates `(u, v)` of `point` inside 2D quad `(va, vb, vc, vd)` matching UE 6 InvBilinear2D.
pub fn inv_bilinear_2d(
    point: FVector,
    va: FVector,
    vb: FVector,
    vc: FVector,
    vd: FVector,
) -> [f64; 2] {
    let e = [vb[0] - va[0], vb[1] - va[1]];
    let f = [vd[0] - va[0], vd[1] - va[1]];
    let g = [va[0] - vb[0] + vc[0] - vd[0], va[1] - vb[1] + vc[1] - vd[1]];
    let h = [point[0] - va[0], point[1] - va[1]];

    let k = 1.0
        / 1.0f64
            .max(e[0] * e[0] + e[1] * e[1])
            .max(f[0] * f[0] + f[1] * f[1]);
    let a = cross2(g, f) * k;
    let b = (cross2(e, f) + cross2(h, g)) * k;
    let c = cross2(h, e) * k;

    let v = if a.abs() > 1.0e-8 {
        let disc = b * b - 4.0 * a * c;
        if disc < 0.0 {
            return [-1.0, -1.0];
        }
        (-b - disc.sqrt()) / (2.0 * a)
    } else if b.abs() > 1.0e-8 {
        -c / b
    } else {
        0.0
    };

    let denom_x = e[0] + g[0] * v;
    let denom_y = e[1] + g[1] * v;
    let u = if denom_x.abs() >= denom_y.abs() {
        if denom_x.abs() > 1.0e-8 {
            (h[0] - f[0] * v) / denom_x
        } else {
            0.0
        }
    } else if denom_y.abs() > 1.0e-8 {
        (h[1] - f[1] * v) / denom_y
    } else {
        0.0
    };
    [u, v]
}

/// 2D scalar cross product `a.x * b.y - a.y * b.x`.
fn cross2(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
