use ue_core::transform::FVector;

use crate::bounding_volume::{FAABB3, FAABBRaycast};

/// Capped cylinder implicit shape aligned with the local Z axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FCylinder {
    pub center: FVector,
    pub radius: f64,
    pub half_height: f64,
}

impl FCylinder {
    /// Construct a capped cylinder from center, radius and half height.
    pub fn new(center: FVector, radius: f64, half_height: f64) -> Result<Self, String> {
        if !radius.is_finite()
            || radius <= 0.
            || !half_height.is_finite()
            || half_height <= 0.
            || !center.iter().all(|value| value.is_finite())
        {
            return Err(format!(
                "Invalid cylinder radius {radius} or half height {half_height}"
            ));
        }
        Ok(Self {
            center,
            radius,
            half_height,
        })
    }

    /// Return the signed distance from a world point to the capped cylinder.
    pub fn signed_distance(&self, point: FVector) -> f64 {
        let x = point[0] - self.center[0];
        let y = point[1] - self.center[1];
        let z = (point[2] - self.center[2]).abs();
        let radial = x.hypot(y) - self.radius;
        let axial = z - self.half_height;
        if radial > 0. && axial > 0. {
            (radial * radial + axial * axial).sqrt()
        } else {
            radial.max(axial)
        }
    }

    /// Return the closest point on the cylinder surface.
    pub fn closest_point(&self, point: FVector) -> FVector {
        let x = point[0] - self.center[0];
        let y = point[1] - self.center[1];
        let radial_length = x.hypot(y);
        let radial_scale = if radial_length > 1e-12 {
            self.radius / radial_length
        } else {
            0.
        };
        let clamped_z = (point[2] - self.center[2]).clamp(-self.half_height, self.half_height);
        [
            self.center[0] + x * radial_scale,
            self.center[1] + y * radial_scale,
            self.center[2] + clamped_z,
        ]
    }

    /// Return the AABB enclosing the cylinder.
    pub fn get_bounding_box(&self) -> FAABB3 {
        FAABB3::new(
            [
                self.center[0] - self.radius,
                self.center[1] - self.radius,
                self.center[2] - self.half_height,
            ],
            [
                self.center[0] + self.radius,
                self.center[1] + self.radius,
                self.center[2] + self.half_height,
            ],
        )
    }

    /// Intersect a finite ray with the capped cylinder side and caps.
    pub fn raycast(&self, start: FVector, direction: FVector, length: f64) -> Option<FAABBRaycast> {
        let origin: FVector = std::array::from_fn(|axis| start[axis] - self.center[axis]);
        let a = direction[0] * direction[0] + direction[1] * direction[1];
        let mut entry = f64::INFINITY;
        let mut exit = -f64::INFINITY;
        if a > 1e-18 {
            let b = 2. * (origin[0] * direction[0] + origin[1] * direction[1]);
            let c = origin[0] * origin[0] + origin[1] * origin[1] - self.radius * self.radius;
            let disc = b * b - 4. * a * c;
            if disc < 0. {
                return None;
            }
            let root = disc.sqrt();
            let t0 = (-b - root) / (2. * a);
            let t1 = (-b + root) / (2. * a);
            let z0 = origin[2] + direction[2] * t0;
            let z1 = origin[2] + direction[2] * t1;
            let limit = self.half_height;
            if z0.abs() <= limit || z1.abs() <= limit {
                entry = entry.min(t0.max(0.));
                exit = exit.max(t1.min(length));
            }
        }
        if direction[2].abs() > 1e-18 {
            for cap in [-self.half_height, self.half_height] {
                let t = (cap - origin[2]) / direction[2];
                if t >= 0. && t <= length {
                    let x = origin[0] + direction[0] * t;
                    let y = origin[1] + direction[1] * t;
                    if x * x + y * y <= self.radius * self.radius {
                        entry = entry.min(t);
                        exit = exit.max(t);
                    }
                }
            }
        }
        if !entry.is_finite() || exit < entry {
            return None;
        }
        Some(FAABBRaycast { entry, exit })
    }
}

/// Compatibility alias for the cylinder type.
pub type TCylinder = FCylinder;
