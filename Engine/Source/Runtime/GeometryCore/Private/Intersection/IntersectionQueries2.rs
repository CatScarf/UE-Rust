use crate::math_util::FMathd;

/// 2D line segment matching UE 6 FSegment2d.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FSegment2d {
    pub p0: [f64; 2],
    pub p1: [f64; 2],
}

/// 2D axis-aligned box matching UE 6 FAxisAlignedBox2d.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FAxisAlignedBox2d {
    pub min: [f64; 2],
    pub max: [f64; 2],
}

/// Test whether 2D segments `s1` and `s2` intersect, returning optional intersection point matching UE 6 IntersectionQueries2.
pub fn find_segment_segment_intersection_2d(s1: &FSegment2d, s2: &FSegment2d) -> Option<[f64; 2]> {
    let r = FMathd::sub2(s1.p1, s1.p0);
    let s = FMathd::sub2(s2.p1, s2.p0);
    let denom = FMathd::cross2(r, s);
    if denom.abs() <= FMathd::ZERO_TOLERANCE {
        return None;
    }
    let qp = FMathd::sub2(s2.p0, s1.p0);
    let t = FMathd::cross2(qp, s) / denom;
    let u = FMathd::cross2(qp, r) / denom;
    if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) {
        Some(FMathd::add2(s1.p0, FMathd::scale2(r, t)))
    } else {
        None
    }
}

/// Test whether 2D point `p` lies inside closed polygon `poly` using ray-casting parity.
pub fn point_in_polygon_2d(p: [f64; 2], poly: &[[f64; 2]]) -> bool {
    let n = poly.len();
    if n < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let a = poly[i];
        let b = poly[j];
        let crosses = (a[1] > p[1]) != (b[1] > p[1]);
        if crosses {
            let x_int = a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
            if p[0] < x_int {
                inside = !inside;
            }
        }
        j = i;
    }
    inside
}

/// Test whether two 2D axis-aligned boxes overlap.
pub fn test_box_box_intersection_2d(a: &FAxisAlignedBox2d, b: &FAxisAlignedBox2d) -> bool {
    a.min[0] <= b.max[0] && a.max[0] >= b.min[0] && a.min[1] <= b.max[1] && a.max[1] >= b.min[1]
}
