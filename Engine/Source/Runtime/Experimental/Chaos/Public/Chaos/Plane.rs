use ue_core::transform::FVector;

/// Infinite plane defined by a point and an outward unit normal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TPlane {
    pub x: FVector,
    pub normal: FVector,
}

impl Default for TPlane {
    /// Construct the default plane through the origin with normal +Z.
    fn default() -> Self {
        Self {
            x: [0.; 3],
            normal: [0., 0., 1.],
        }
    }
}

impl TPlane {
    /// Construct a plane from a point and a non-degenerate normal.
    pub fn new(x: FVector, normal: FVector) -> Result<Self, String> {
        let length = normal[0].hypot(normal[1]).hypot(normal[2]);
        if !x.iter().all(|value| value.is_finite())
            || !normal.iter().all(|value| value.is_finite())
            || length <= 1e-12
        {
            return Err("Invalid plane origin or normal".into());
        }
        Ok(Self {
            x,
            normal: normal.map(|value| value / length),
        })
    }

    /// Compute the signed distance from a point to the plane.
    pub fn signed_distance(&self, point: FVector) -> f64 {
        (point[0] - self.x[0]) * self.normal[0]
            + (point[1] - self.x[1]) * self.normal[1]
            + (point[2] - self.x[2]) * self.normal[2]
    }

    /// Project a point onto the plane.
    pub fn project(&self, point: FVector) -> FVector {
        let distance = self.signed_distance(point);
        std::array::from_fn(|axis| point[axis] - self.normal[axis] * distance)
    }

    /// Intersect a ray with the plane and return its distance and hit point.
    pub fn line_intersect(&self, start: FVector, direction: FVector) -> Option<(f64, FVector)> {
        let denominator = direction[0] * self.normal[0]
            + direction[1] * self.normal[1]
            + direction[2] * self.normal[2];
        if denominator.abs() <= 1e-12 {
            return None;
        }
        let numerator = (self.x[0] - start[0]) * self.normal[0]
            + (self.x[1] - start[1]) * self.normal[1]
            + (self.x[2] - start[2]) * self.normal[2];
        let t = numerator / denominator;
        let point = std::array::from_fn(|axis| start[axis] + direction[axis] * t);
        Some((t, point))
    }
}

/// Double precision plane alias.
pub type FPlane = TPlane;
