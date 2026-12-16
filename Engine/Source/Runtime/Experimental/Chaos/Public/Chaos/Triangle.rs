use ue_core::transform::FVector;

/// Dot product of two vectors.
fn dot(left: FVector, right: FVector) -> f64 {
    left[0] * right[0] + left[1] * right[1] + left[2] * right[2]
}

/// Cross product of two vectors.
fn cross(left: FVector, right: FVector) -> FVector {
    [
        left[1] * right[2] - left[2] * right[1],
        left[2] * right[0] - left[0] * right[2],
        left[0] * right[1] - left[1] * right[0],
    ]
}

/// Closest point on a segment to a query point.
fn closest_on_segment(point: FVector, start: FVector, end: FVector) -> FVector {
    let delta: FVector = std::array::from_fn(|axis| end[axis] - start[axis]);
    let length_squared = dot(delta, delta);
    if length_squared <= 1e-18 {
        return start;
    }
    let relative: FVector = std::array::from_fn(|axis| point[axis] - start[axis]);
    let t = (dot(relative, delta) / length_squared).clamp(0., 1.);
    std::array::from_fn(|axis| start[axis] + delta[axis] * t)
}

/// Triangle geometry with three vertices and barycentric helpers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TTriangle {
    pub vertices: [FVector; 3],
}

impl Default for TTriangle {
    /// Construct a degenerate triangle at the origin.
    fn default() -> Self {
        Self {
            vertices: [[0.; 3]; 3],
        }
    }
}

impl TTriangle {
    /// Construct a triangle from three vertices.
    pub fn new(vertices: [FVector; 3]) -> Self {
        Self { vertices }
    }

    /// Return one triangle vertex.
    pub fn get_vertex(&self, index: usize) -> Result<FVector, String> {
        self.vertices
            .get(index)
            .copied()
            .ok_or_else(|| format!("Triangle vertex {index} is out of range"))
    }

    /// Compute the unnormalized surface normal.
    pub fn get_raw_normal(&self) -> FVector {
        let edge0: FVector =
            std::array::from_fn(|axis| self.vertices[1][axis] - self.vertices[0][axis]);
        let edge1: FVector =
            std::array::from_fn(|axis| self.vertices[2][axis] - self.vertices[0][axis]);
        cross(edge0, edge1)
    }

    /// Compute the normalized triangle normal.
    pub fn get_normal(&self) -> FVector {
        let raw = self.get_raw_normal();
        let length = raw[0].hypot(raw[1]).hypot(raw[2]);
        if length > 1e-12 {
            raw.map(|value| value / length)
        } else {
            [0., 0., 0.]
        }
    }

    /// Compute the triangle area.
    pub fn get_area(&self) -> f64 {
        let raw = self.get_raw_normal();
        0.5 * raw[0].hypot(raw[1]).hypot(raw[2])
    }

    /// Compute the triangle centroid.
    pub fn get_centroid(&self) -> FVector {
        std::array::from_fn(|axis| {
            (self.vertices[0][axis] + self.vertices[1][axis] + self.vertices[2][axis]) / 3.
        })
    }

    /// Convert a point into triangle barycentric coordinates.
    pub fn to_barycentric(&self, point: FVector) -> FVector {
        let edge0: FVector =
            std::array::from_fn(|axis| self.vertices[1][axis] - self.vertices[0][axis]);
        let edge1: FVector =
            std::array::from_fn(|axis| self.vertices[2][axis] - self.vertices[0][axis]);
        let relative: FVector = std::array::from_fn(|axis| point[axis] - self.vertices[0][axis]);
        let d00 = dot(edge0, edge0);
        let d01 = dot(edge0, edge1);
        let d11 = dot(edge1, edge1);
        let d20 = dot(relative, edge0);
        let d21 = dot(relative, edge1);
        let denominator = d00 * d11 - d01 * d01;
        if denominator.abs() <= 1e-18 {
            return [1., 0., 0.];
        }
        let v = (d11 * d20 - d01 * d21) / denominator;
        let w = (d00 * d21 - d01 * d20) / denominator;
        [1. - v - w, v, w]
    }

    /// Build a point from triangle barycentric coordinates.
    pub fn from_barycentric(&self, barycentric: FVector) -> FVector {
        std::array::from_fn(|axis| {
            self.vertices[0][axis] * barycentric[0]
                + self.vertices[1][axis] * barycentric[1]
                + self.vertices[2][axis] * barycentric[2]
        })
    }

    /// Project a point onto the triangle and return the closest surface point.
    pub fn project_point(&self, point: FVector) -> FVector {
        let barycentric = self.to_barycentric(point);
        if barycentric.iter().all(|value| *value >= 0.) {
            return self.from_barycentric(barycentric);
        }
        let edges = [
            (self.vertices[0], self.vertices[1]),
            (self.vertices[1], self.vertices[2]),
            (self.vertices[2], self.vertices[0]),
        ];
        let mut best = self.vertices[0];
        let mut best_distance = f64::INFINITY;
        for (start, end) in edges {
            let candidate = closest_on_segment(point, start, end);
            let delta: FVector = std::array::from_fn(|axis| candidate[axis] - point[axis]);
            let distance = dot(delta, delta);
            if distance < best_distance {
                best_distance = distance;
                best = candidate;
            }
        }
        best
    }
}

/// Double precision triangle alias.
pub type FTriangle = TTriangle;
