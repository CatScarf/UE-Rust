use ue_core::transform::{FQuat, FVector};

use crate::{FAABB3, FAABBRaycast};

/// Subtract two vectors component-wise.
fn subtract(a: FVector, b: FVector) -> FVector {
    std::array::from_fn(|axis| a[axis] - b[axis])
}

/// Add two vectors component-wise.
fn add(a: FVector, b: FVector) -> FVector {
    std::array::from_fn(|axis| a[axis] + b[axis])
}

/// Validate and normalize a quaternion before storing it in a box.
fn normalize_quaternion(rotation: FQuat) -> Result<FQuat, String> {
    if !rotation.0.iter().all(|value| value.is_finite()) {
        return Err(format!("Invalid box rotation {:?}", rotation.0));
    }
    let norm = rotation
        .0
        .iter()
        .map(|value| value * value)
        .sum::<f64>()
        .sqrt();
    if !norm.is_finite() || norm <= f64::EPSILON {
        return Err(format!("Degenerate box rotation {:?}", rotation.0));
    }
    Ok(FQuat(rotation.0.map(|value| value / norm)))
}

/// Oriented box described by a center, half extents and rotation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FImplicitBox3 {
    pub center: FVector,
    pub extent: FVector,
    pub rotation: FQuat,
}

impl FImplicitBox3 {
    /// Local face vertex order matching the Chaos box topology.
    pub const FACES: [[usize; 4]; 6] = [
        [0, 4, 6, 2],
        [0, 1, 5, 4],
        [0, 2, 3, 1],
        [1, 3, 7, 5],
        [2, 6, 7, 3],
        [4, 5, 7, 6],
    ];

    /// Local outward normals ordered as negative axes followed by positive axes.
    pub const LOCAL_NORMALS: [[f64; 3]; 6] = [
        [-1., 0., 0.],
        [0., -1., 0.],
        [0., 0., -1.],
        [1., 0., 0.],
        [0., 1., 0.],
        [0., 0., 1.],
    ];

    /// Construct an oriented box from finite non-negative half extents.
    pub fn new(center: FVector, extent: FVector, rotation: FQuat) -> Result<Self, String> {
        if !center.iter().all(|value| value.is_finite()) {
            return Err(format!("Invalid box center {center:?}"));
        }
        if extent.iter().any(|value| !value.is_finite() || *value < 0.) {
            return Err(format!("Invalid box half extents {extent:?}"));
        }
        Ok(Self {
            center,
            extent,
            rotation: normalize_quaternion(rotation)?,
        })
    }

    /// Construct an axis-aligned box with an identity rotation.
    pub fn axis_aligned(center: FVector, extent: FVector) -> Result<Self, String> {
        Self::new(center, extent, FQuat([0., 0., 0., 1.]))
    }

    /// Transform a world point into the local box frame.
    pub fn world_to_local(&self, point: FVector) -> FVector {
        self.rotation.inverse().rotate(subtract(point, self.center))
    }

    /// Transform a local point into world space.
    pub fn local_to_world(&self, local: FVector) -> FVector {
        add(self.center, self.rotation.rotate(local))
    }

    /// Compute the eight world-space corners in the Chaos box vertex order.
    pub fn vertices(&self) -> [FVector; 8] {
        std::array::from_fn(|index| {
            let local = std::array::from_fn(|axis| {
                if index & (1 << axis) == 0 {
                    -self.extent[axis]
                } else {
                    self.extent[axis]
                }
            });
            self.local_to_world(local)
        })
    }

    /// Compute the six world-space face normals.
    pub fn normals(&self) -> [[f64; 3]; 6] {
        Self::LOCAL_NORMALS.map(|normal| self.rotation.rotate(normal))
    }

    /// Select the box point furthest along a world direction.
    pub fn support(&self, direction: FVector) -> FVector {
        let local_direction = self.rotation.inverse().rotate(direction);
        let offset = std::array::from_fn(|axis| {
            if local_direction[axis] >= 0. {
                self.extent[axis]
            } else {
                -self.extent[axis]
            }
        });
        self.local_to_world(offset)
    }

    /// Clamp a world point to the nearest location inside the box.
    pub fn closest_point(&self, point: FVector) -> FVector {
        let local = self.world_to_local(point);
        let clamped =
            std::array::from_fn(|axis| local[axis].clamp(-self.extent[axis], self.extent[axis]));
        self.local_to_world(clamped)
    }

    /// Report whether a world point lies inside or on the box.
    pub fn contains(&self, point: FVector) -> bool {
        let local = self.world_to_local(point);
        (0..3).all(|axis| local[axis].abs() <= self.extent[axis])
    }

    /// Compute the signed distance from a world point, negative when inside.
    pub fn signed_distance(&self, point: FVector) -> f64 {
        self.phi_with_normal(point).0
    }

    /// Compute the signed distance and world-space outward normal for a point.
    pub fn phi_with_normal(&self, point: FVector) -> (f64, FVector) {
        let local_point = self.world_to_local(point);
        let local_bounds = FAABB3::new(self.extent.map(|value| -value), self.extent);
        let (distance, local_normal) = local_bounds.phi_with_normal(local_point);
        (distance, self.rotation.rotate(local_normal))
    }

    /// Intersect a finite world-space ray with the oriented box.
    pub fn raycast(&self, start: FVector, direction: FVector, length: f64) -> Option<FAABBRaycast> {
        if !start.iter().all(|value| value.is_finite())
            || !direction.iter().all(|value| value.is_finite())
        {
            return None;
        }
        let local_start = self.world_to_local(start);
        let local_direction = self.rotation.inverse().rotate(direction);
        let local_bounds = FAABB3::new(self.extent.map(|value| -value), self.extent);
        local_bounds.raycast(local_start, local_direction, length)
    }

    /// Compute the axis-aligned world bounds enclosing every corner.
    pub fn to_aabb(&self) -> FAABB3 {
        FAABB3::from_points(&self.vertices())
    }

    /// Compute the enclosed volume.
    pub fn volume(&self) -> f64 {
        8. * self.extent[0] * self.extent[1] * self.extent[2]
    }

    /// Compute the diagonal inertia tensor of a solid box around its center.
    pub fn inertia_tensor(&self, mass: f64) -> [[f64; 3]; 3] {
        let [x, y, z] = self.extent;
        let factor = mass / 3.;
        [
            [factor * (y * y + z * z), 0., 0.],
            [0., factor * (x * x + z * z), 0.],
            [0., 0., factor * (x * x + y * y)],
        ]
    }
}
