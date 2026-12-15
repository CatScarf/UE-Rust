use ue_core::transform::{FTransform, FVector};

/// Compute the closest point on a segment and its barycentric weights.
fn closest_segment(a: FVector, b: FVector) -> (FVector, [f64; 2]) {
    let ab: FVector = std::array::from_fn(|axis| b[axis] - a[axis]);
    let denominator = ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2];
    if denominator <= 1e-18 {
        return (a, [1., 0.]);
    }
    let negative_a = -dot(a, ab);
    let t = (negative_a / denominator).clamp(0., 1.);
    (
        std::array::from_fn(|axis| a[axis] + ab[axis] * t),
        [1. - t, t],
    )
}

/// Dot product of two vectors.
fn dot(left: FVector, right: FVector) -> f64 {
    left[0] * right[0] + left[1] * right[1] + left[2] * right[2]
}

/// Compute the closest point on a triangle and its barycentric weights.
fn closest_triangle(a: FVector, b: FVector, c: FVector) -> (FVector, [f64; 3]) {
    let ab: FVector = std::array::from_fn(|axis| b[axis] - a[axis]);
    let ac: FVector = std::array::from_fn(|axis| c[axis] - a[axis]);
    let ap: FVector = std::array::from_fn(|axis| -a[axis]);
    let d1 = dot(ab, ap);
    let d2 = dot(ac, ap);
    if d1 <= 0. && d2 <= 0. {
        return (a, [1., 0., 0.]);
    }
    let bp: FVector = std::array::from_fn(|axis| -b[axis]);
    let d3 = dot(ab, bp);
    let d4 = dot(ac, bp);
    if d3 >= 0. && d4 <= d3 {
        return (b, [0., 1., 0.]);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0. && d1 >= 0. && d3 <= 0. {
        let v = d1 / (d1 - d3);
        return (
            std::array::from_fn(|axis| a[axis] + ab[axis] * v),
            [1. - v, v, 0.],
        );
    }
    let cp: FVector = std::array::from_fn(|axis| -c[axis]);
    let d5 = dot(ab, cp);
    let d6 = dot(ac, cp);
    if d6 >= 0. && d5 <= d6 {
        return (c, [0., 0., 1.]);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0. && d2 >= 0. && d6 <= 0. {
        let w = d2 / (d2 - d6);
        return (
            std::array::from_fn(|axis| a[axis] + ac[axis] * w),
            [1. - w, 0., w],
        );
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0. && (d4 - d3) >= 0. && (d5 - d6) >= 0. {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return (
            std::array::from_fn(|axis| b[axis] + (c[axis] - b[axis]) * w),
            [0., 1. - w, w],
        );
    }
    let denominator = 1. / (va + vb + vc);
    let v = vb * denominator;
    let w = vc * denominator;
    let u = 1. - v - w;
    (
        std::array::from_fn(|axis| a[axis] * u + b[axis] * v + c[axis] * w),
        [u, v, w],
    )
}

/// Compute the closest point to the origin on a simplex of one to four points.
fn simplex_closest(points: &[FVector]) -> (FVector, [f64; 4]) {
    match points.len() {
        0 => ([0.; 3], [0.; 4]),
        1 => (points[0], [1., 0., 0., 0.]),
        2 => {
            let (closest, weights) = closest_segment(points[0], points[1]);
            (closest, [weights[0], weights[1], 0., 0.])
        }
        3 => {
            let (closest, weights) = closest_triangle(points[0], points[1], points[2]);
            (closest, [weights[0], weights[1], weights[2], 0.])
        }
        _ => {
            let faces = [[0usize, 1, 2], [0, 1, 3], [0, 2, 3], [1, 2, 3]];
            let mut best = (points[0], [1., 0., 0., 0.]);
            let mut best_distance = dot(points[0], points[0]);
            for face in faces {
                let (closest, weights) =
                    closest_triangle(points[face[0]], points[face[1]], points[face[2]]);
                let distance = dot(closest, closest);
                if distance < best_distance {
                    let mut barycentric = [0.; 4];
                    barycentric[face[0]] = weights[0];
                    barycentric[face[1]] = weights[1];
                    barycentric[face[2]] = weights[2];
                    best = (closest, barycentric);
                    best_distance = distance;
                }
            }
            best
        }
    }
}

/// Warm-start simplex data stored between GJK iterations.
#[derive(Clone, Debug)]
pub struct TGJKSimplexData {
    pub as_: [FVector; 4],
    pub bs: [FVector; 4],
    pub barycentric: [f64; 4],
    pub num_verts: usize,
}

impl Default for TGJKSimplexData {
    /// Construct empty GJK simplex data.
    fn default() -> Self {
        Self {
            as_: [[0.; 3]; 4],
            bs: [[0.; 3]; 4],
            barycentric: [0.; 4],
            num_verts: 0,
        }
    }
}

impl TGJKSimplexData {
    /// Construct empty GJK simplex data.
    pub fn new() -> Self {
        Self::default()
    }

    /// Clear the stored simplex vertex count.
    pub fn reset(&mut self) {
        self.num_verts = 0;
    }

    /// Save the current simplex vertex count.
    pub fn save(&mut self, num_verts: usize) -> Result<(), String> {
        if num_verts > 4 {
            return Err(format!("GJK simplex cannot hold {num_verts} vertices"));
        }
        self.num_verts = num_verts;
        Ok(())
    }

    /// Restore the simplex at a relative transform and return the separation normal.
    pub fn restore(&mut self, b_to_a: &FTransform, epsilon: f64) -> Option<(usize, FVector, f64)> {
        if self.num_verts == 0 || self.num_verts > 4 {
            return None;
        }
        let count = self.num_verts;
        let mut points = [[0.; 3]; 4];
        for index in 0..count {
            let rotated = b_to_a.rotation.rotate(self.bs[index]);
            let transformed_b: FVector =
                std::array::from_fn(|axis| rotated[axis] + b_to_a.translation[axis]);
            points[index] = std::array::from_fn(|axis| self.as_[index][axis] - transformed_b[axis]);
        }
        let (closest, barycentric) = simplex_closest(&points[..count]);
        self.barycentric = barycentric;
        let distance = closest[0].hypot(closest[1]).hypot(closest[2]);
        if distance > epsilon && distance > 1e-18 {
            Some((count, closest.map(|value| value / distance), distance))
        } else {
            self.num_verts = 0;
            None
        }
    }
}

/// GJK warm-start data alias at default precision.
pub type FGJKSimplexData = TGJKSimplexData;
