use crate::math_util::{FAxisAlignedBox3d, FMathd};

/// Orthonormal 3D coordinate frame matching UE 6 FFrame3d.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FFrame3d {
    pub origin: [f64; 3],
    pub axis_x: [f64; 3],
    pub axis_y: [f64; 3],
    pub axis_z: [f64; 3],
}

impl Default for FFrame3d {
    /// Construct an identity frame at the origin.
    fn default() -> Self {
        Self::identity()
    }
}

impl FFrame3d {
    /// Construct an identity frame at the origin.
    pub const fn identity() -> Self {
        Self {
            origin: [0.0; 3],
            axis_x: [1.0, 0.0, 0.0],
            axis_y: [0.0, 1.0, 0.0],
            axis_z: [0.0, 0.0, 1.0],
        }
    }

    /// Evaluate a point at local frame coordinates `(x, y, z)`.
    pub fn point_at(&self, x: f64, y: f64, z: f64) -> [f64; 3] {
        [
            self.origin[0] + self.axis_x[0] * x + self.axis_y[0] * y + self.axis_z[0] * z,
            self.origin[1] + self.axis_x[1] * x + self.axis_y[1] * y + self.axis_z[1] * z,
            self.origin[2] + self.axis_x[2] * x + self.axis_y[2] * y + self.axis_z[2] * z,
        ]
    }

    /// Transform a world point into local frame coordinates.
    pub fn to_frame_point(&self, world_point: [f64; 3]) -> [f64; 3] {
        let d = FMathd::sub3(world_point, self.origin);
        [
            FMathd::dot3(d, self.axis_x),
            FMathd::dot3(d, self.axis_y),
            FMathd::dot3(d, self.axis_z),
        ]
    }
}

/// Oriented 3D bounding box matching UE 6 FOrientedBox3d.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FOrientedBox3d {
    pub frame: FFrame3d,
    pub extents: [f64; 3],
}

impl Default for FOrientedBox3d {
    /// Construct a box with identity frame and unit half-extents.
    fn default() -> Self {
        Self {
            frame: FFrame3d::identity(),
            extents: [1.0; 3],
        }
    }
}

impl FOrientedBox3d {
    /// Construct an oriented box from an axis-aligned box.
    pub fn from_aabb(aabb: &FAxisAlignedBox3d) -> Self {
        Self {
            frame: FFrame3d {
                origin: aabb.center(),
                ..FFrame3d::identity()
            },
            extents: aabb.extents(),
        }
    }

    /// Construct a unit box centered at origin.
    pub const fn unit_zero_centered() -> Self {
        Self {
            frame: FFrame3d::identity(),
            extents: [0.5; 3],
        }
    }

    /// Return the 8 world-space corner points of this oriented box.
    pub fn corners(&self) -> [[f64; 3]; 8] {
        let e = self.extents;
        [
            self.frame.point_at(-e[0], -e[1], -e[2]),
            self.frame.point_at(e[0], -e[1], -e[2]),
            self.frame.point_at(e[0], e[1], -e[2]),
            self.frame.point_at(-e[0], e[1], -e[2]),
            self.frame.point_at(-e[0], -e[1], e[2]),
            self.frame.point_at(e[0], -e[1], e[2]),
            self.frame.point_at(e[0], e[1], e[2]),
            self.frame.point_at(-e[0], e[1], e[2]),
        ]
    }

    /// Return the box volume `8 * ex * ey * ez`.
    pub fn volume(&self) -> f64 {
        8.0 * self.extents[0] * self.extents[1] * self.extents[2]
    }

    /// Return true when `point` lies inside or on this oriented box.
    pub fn contains(&self, point: [f64; 3]) -> bool {
        let local = self.frame.to_frame_point(point);
        local[0].abs() <= self.extents[0]
            && local[1].abs() <= self.extents[1]
            && local[2].abs() <= self.extents[2]
    }

    /// Return the closest point on or inside this box to `point`.
    pub fn closest_point(&self, point: [f64; 3]) -> [f64; 3] {
        let local = self.frame.to_frame_point(point);
        self.frame.point_at(
            local[0].clamp(-self.extents[0], self.extents[0]),
            local[1].clamp(-self.extents[1], self.extents[1]),
            local[2].clamp(-self.extents[2], self.extents[2]),
        )
    }

    /// Return squared Euclidean distance from `point` to this box (`0.0` if inside).
    pub fn distance_squared(&self, point: [f64; 3]) -> f64 {
        let local = self.frame.to_frame_point(point);
        let mut d2 = 0.0;
        for c in 0..3 {
            let excess = local[c].abs() - self.extents[c];
            if excess > 0.0 {
                d2 += excess * excess;
            }
        }
        d2
    }

    /// Compute the axis-aligned bounding box enclosing all 8 corners.
    pub fn to_aabb(&self) -> FAxisAlignedBox3d {
        let mut aabb = FAxisAlignedBox3d::empty();
        for c in self.corners() {
            aabb.contain(c);
        }
        aabb
    }
}
