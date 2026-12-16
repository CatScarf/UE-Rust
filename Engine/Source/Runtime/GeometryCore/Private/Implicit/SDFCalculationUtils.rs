use crate::math_util::FMathd;

/// Compute unsigned Euclidean distance from point `x0` to segment `(x1, x2)` matching UE 6 PointSegmentDistance.
pub fn point_segment_distance(x0: [f64; 3], x1: [f64; 3], x2: [f64; 3]) -> f64 {
    let dx = FMathd::sub3(x2, x1);
    let m2 = FMathd::len_sq3(dx);
    if m2 <= FMathd::ZERO_TOLERANCE {
        return FMathd::dist3(x0, x1);
    }
    let s12 = (FMathd::dot3(dx, FMathd::sub3(x2, x0)) / m2).clamp(0.0, 1.0);
    let closest = FMathd::add3(FMathd::scale3(x1, s12), FMathd::scale3(x2, 1.0 - s12));
    FMathd::dist3(x0, closest)
}

/// Compute exact Euclidean distance from `x0` to triangle `(x1, x2, x3)` matching UE 6 PointTriangleDistance.
pub fn point_triangle_distance(x0: [f64; 3], x1: [f64; 3], x2: [f64; 3], x3: [f64; 3]) -> f64 {
    let x13 = FMathd::sub3(x1, x3);
    let x23 = FMathd::sub3(x2, x3);
    let x03 = FMathd::sub3(x0, x3);
    let m13 = FMathd::len_sq3(x13);
    let m23 = FMathd::len_sq3(x23);
    let d = FMathd::dot3(x13, x23);
    let invdet = 1.0 / (m13 * m23 - d * d).max(1.0e-30);
    let a = FMathd::dot3(x13, x03);
    let b = FMathd::dot3(x23, x03);
    let w23 = invdet * (m23 * a - d * b);
    let w31 = invdet * (m13 * b - d * a);
    let w12 = 1.0 - w23 - w31;
    if w23 >= 0.0 && w31 >= 0.0 && w12 >= 0.0 {
        let proj = [
            w23 * x1[0] + w31 * x2[0] + w12 * x3[0],
            w23 * x1[1] + w31 * x2[1] + w12 * x3[1],
            w23 * x1[2] + w31 * x2[2] + w12 * x3[2],
        ];
        return FMathd::dist3(x0, proj);
    }
    if w23 > 0.0 {
        point_segment_distance(x0, x1, x2).min(point_segment_distance(x0, x1, x3))
    } else if w31 > 0.0 {
        point_segment_distance(x0, x1, x2).min(point_segment_distance(x0, x2, x3))
    } else {
        point_segment_distance(x0, x1, x3).min(point_segment_distance(x0, x2, x3))
    }
}

/// Compute SOS-disambiguated orientation (`-1`, `+1`, or `0`) and twice signed area matching UE 6 Orientation.
pub fn orientation_2d(x1: f64, y1: f64, x2: f64, y2: f64) -> (i32, f64) {
    let twice_area = y1 * x2 - x1 * y2;
    let sign = if twice_area > 0.0 {
        1
    } else if twice_area < 0.0 {
        -1
    } else if y2 > y1 {
        1
    } else if y2 < y1 {
        -1
    } else if x1 > x2 {
        1
    } else if x1 < x2 {
        -1
    } else {
        0
    };
    (sign, twice_area)
}

/// Test whether 2D point `(x0, y0)` lies inside triangle `(x1,y1)-(x2,y2)-(x3,y3)` and return barycentric weights.
#[allow(clippy::too_many_arguments)]
pub fn point_in_triangle_2d(
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
    x3: f64,
    y3: f64,
) -> Option<[f64; 3]> {
    let (s1, a) = orientation_2d(x2 - x0, y2 - y0, x3 - x0, y3 - y0);
    let (s2, b) = orientation_2d(x3 - x0, y3 - y0, x1 - x0, y1 - y0);
    if s1 != s2 {
        return None;
    }
    let (s3, c) = orientation_2d(x1 - x0, y1 - y0, x2 - x0, y2 - y0);
    if s1 != s3 {
        return None;
    }
    let sum = a + b + c;
    if sum.abs() <= 1.0e-30 {
        return None;
    }
    Some([a / sum, b / sum, c / sum])
}
