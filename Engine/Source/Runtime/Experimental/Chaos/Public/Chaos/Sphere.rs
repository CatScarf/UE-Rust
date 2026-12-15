use ue_core::transform::FVector;

use crate::bounding_volume::{FAABB3, FAABBRaycast};

/// Sphere implicit shape matching the upstream TSphere type.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TSphere {
    pub center: FVector,
    pub radius: f64,
}

impl TSphere {
    /// Construct a sphere from a center and positive radius.
    pub fn new(center: FVector, radius: f64) -> Result<Self, String> {
        if !radius.is_finite() || radius <= 0. || !center.iter().all(|value| value.is_finite()) {
            return Err(format!(
                "Invalid sphere center {center:?} or radius {radius}"
            ));
        }
        Ok(Self { center, radius })
    }

    /// Return the signed distance from a world point to the sphere.
    pub fn signed_distance(&self, point: FVector) -> f64 {
        let offset: FVector = std::array::from_fn(|axis| point[axis] - self.center[axis]);
        offset[0].hypot(offset[1]).hypot(offset[2]) - self.radius
    }

    /// Return the closest sphere surface point to a world point.
    pub fn closest_point(&self, point: FVector) -> FVector {
        let offset: FVector = std::array::from_fn(|axis| point[axis] - self.center[axis]);
        let length = offset[0].hypot(offset[1]).hypot(offset[2]);
        let direction = if length > 1e-12 {
            offset.map(|value| value / length)
        } else {
            [0., 0., 1.]
        };
        std::array::from_fn(|axis| self.center[axis] + direction[axis] * self.radius)
    }

    /// Return the AABB enclosing the sphere.
    pub fn get_bounding_box(&self) -> FAABB3 {
        FAABB3::new(
            std::array::from_fn(|axis| self.center[axis] - self.radius),
            std::array::from_fn(|axis| self.center[axis] + self.radius),
        )
    }

    /// Intersect a finite ray with the sphere.
    pub fn raycast(&self, start: FVector, direction: FVector, length: f64) -> Option<FAABBRaycast> {
        let direction_squared =
            direction[0] * direction[0] + direction[1] * direction[1] + direction[2] * direction[2];
        if direction_squared <= 1e-18 || length <= 0. {
            return None;
        }
        let offset: FVector = std::array::from_fn(|axis| start[axis] - self.center[axis]);
        let b = offset[0] * direction[0] + offset[1] * direction[1] + offset[2] * direction[2];
        let c = offset[0] * offset[0] + offset[1] * offset[1] + offset[2] * offset[2]
            - self.radius * self.radius;
        let disc = b * b - direction_squared * c;
        if disc < 0. {
            return None;
        }
        let root = disc.sqrt();
        let entry = (-b - root) / direction_squared;
        let exit = (-b + root) / direction_squared;
        if exit < 0. || entry > length {
            return None;
        }
        Some(FAABBRaycast {
            entry: entry.max(0.),
            exit: exit.min(length),
        })
    }
}

/// Compatibility alias for the 3D real sphere instance.
pub type FSphere = TSphere;
