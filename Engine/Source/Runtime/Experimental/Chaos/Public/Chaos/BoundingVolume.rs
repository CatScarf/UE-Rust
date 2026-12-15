use ue_core::transform::FVector;

/// Ray entry and exit distances against a convex bound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FAABBRaycast {
    pub entry: f64,
    pub exit: f64,
}

/// Compute the Euclidean length of a vector.
fn vector_length(v: FVector) -> f64 {
    v[0].hypot(v[1]).hypot(v[2])
}

/// Subtract two vectors component-wise.
fn subtract(a: FVector, b: FVector) -> FVector {
    std::array::from_fn(|i| a[i] - b[i])
}

/// Check that every component is finite.
fn finite(v: FVector) -> bool {
    v.iter().all(|value| value.is_finite())
}

/// Axis-aligned bounding box with inclusive minimum and maximum corners.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FAABB3 {
    pub min: FVector,
    pub max: FVector,
}

impl FAABB3 {
    /// Construct an AABB from its minimum and maximum corners.
    pub fn new(min: FVector, max: FVector) -> Self {
        Self { min, max }
    }

    /// Construct the inverted sentinel representing an empty AABB.
    pub fn empty() -> Self {
        Self {
            min: [f64::MAX; 3],
            max: [-f64::MAX; 3],
        }
    }

    /// Construct the largest representable AABB.
    pub fn full() -> Self {
        Self {
            min: [-f64::MAX; 3],
            max: [f64::MAX; 3],
        }
    }

    /// Construct a zero-extent AABB at the origin.
    pub fn zero() -> Self {
        Self {
            min: [0.; 3],
            max: [0.; 3],
        }
    }

    /// Construct a zero-extent AABB at one point.
    pub fn from_point(point: FVector) -> Self {
        Self {
            min: point,
            max: point,
        }
    }

    /// Bound every supplied point, returning an empty AABB for no points.
    pub fn from_points(points: &[FVector]) -> Self {
        let mut bounds = Self::empty();
        for &point in points {
            bounds.grow_to_include_point(point);
        }
        bounds
    }

    /// Report whether the AABB is inverted and therefore empty.
    pub fn is_empty(&self) -> bool {
        self.min[0] > self.max[0] || self.min[1] > self.max[1] || self.min[2] > self.max[2]
    }

    /// Report whether all corners are finite and ordered.
    pub fn is_valid(&self) -> bool {
        finite(self.min)
            && finite(self.max)
            && self.min.iter().zip(self.max.iter()).all(|(a, b)| a <= b)
    }

    /// Report whether both AABBs share at least one point.
    pub fn intersects(&self, other: &Self) -> bool {
        (0..3).all(|axis| self.min[axis] <= other.max[axis] && self.max[axis] >= other.min[axis])
    }

    /// Report whether a point lies inside or on the AABB.
    pub fn contains_point(&self, point: FVector) -> bool {
        (0..3).all(|axis| point[axis] >= self.min[axis] && point[axis] <= self.max[axis])
    }

    /// Report whether a point lies within the AABB after expanding every face.
    pub fn contains_point_with_tolerance(&self, point: FVector, tolerance: f64) -> bool {
        (0..3).all(|axis| {
            point[axis] >= self.min[axis] - tolerance && point[axis] <= self.max[axis] + tolerance
        })
    }

    /// Report whether another AABB lies entirely inside this AABB.
    pub fn contains(&self, other: &Self) -> bool {
        if other.is_empty() {
            return true;
        }
        (0..3).all(|axis| self.min[axis] <= other.min[axis] && self.max[axis] >= other.max[axis])
    }

    /// Compute the shared region of two AABBs.
    pub fn intersection(&self, other: &Self) -> Option<Self> {
        if !self.intersects(other) {
            return None;
        }
        Some(Self {
            min: std::array::from_fn(|axis| self.min[axis].max(other.min[axis])),
            max: std::array::from_fn(|axis| self.max[axis].min(other.max[axis])),
        })
    }

    /// Compute the smallest AABB containing both inputs.
    pub fn union(&self, other: &Self) -> Self {
        Self {
            min: std::array::from_fn(|axis| self.min[axis].min(other.min[axis])),
            max: std::array::from_fn(|axis| self.max[axis].max(other.max[axis])),
        }
    }

    /// Expand the AABB to include one point.
    pub fn grow_to_include_point(&mut self, point: FVector) {
        for axis in 0..3 {
            self.min[axis] = self.min[axis].min(point[axis]);
            self.max[axis] = self.max[axis].max(point[axis]);
        }
    }

    /// Expand the AABB to include another AABB.
    pub fn grow_to_include(&mut self, other: &Self) {
        for axis in 0..3 {
            self.min[axis] = self.min[axis].min(other.min[axis]);
            self.max[axis] = self.max[axis].max(other.max[axis]);
        }
    }

    /// Expand every face by a scalar thickness.
    pub fn thicken(&mut self, thickness: f64) {
        for axis in 0..3 {
            self.min[axis] -= thickness;
            self.max[axis] += thickness;
        }
    }

    /// Expand every face by the matching thickness component.
    pub fn thicken_symmetrically(&mut self, thickness: FVector) {
        for axis in 0..3 {
            self.min[axis] -= thickness[axis];
            self.max[axis] += thickness[axis];
        }
    }

    /// Shrink every face by the matching thickness component.
    pub fn shrink_symmetrically(&mut self, thickness: FVector) {
        for axis in 0..3 {
            self.min[axis] += thickness[axis];
            self.max[axis] -= thickness[axis];
        }
    }

    /// Grow the AABB by one vector on both sides.
    pub fn grow_by_vector(&mut self, extent: FVector) {
        self.thicken_symmetrically(extent);
    }

    /// Translate the AABB by one vector.
    pub fn move_by_vector(&mut self, offset: FVector) {
        for axis in 0..3 {
            self.min[axis] += offset[axis];
            self.max[axis] += offset[axis];
        }
    }

    /// Reset the AABB to the empty sentinel.
    pub fn clear(&mut self) {
        *self = Self::empty();
    }

    /// Compute the center point of the AABB.
    pub fn center(&self) -> FVector {
        std::array::from_fn(|axis| (self.min[axis] + self.max[axis]) * 0.5)
    }

    /// Compute the full side lengths of the AABB.
    pub fn extents(&self) -> FVector {
        std::array::from_fn(|axis| (self.max[axis] - self.min[axis]).max(0.))
    }

    /// Compute the surface area used by dynamic tree heuristics.
    pub fn area(&self) -> f64 {
        let [x, y, z] = self.extents();
        2. * (x * y + x * z + y * z)
    }

    /// Compute the enclosed volume.
    pub fn volume(&self) -> f64 {
        let [x, y, z] = self.extents();
        x * y * z
    }

    /// Return the axis with the largest side length.
    pub fn largest_axis(&self) -> usize {
        let extents = self.extents();
        let mut axis = 0;
        for candidate in 1..3 {
            if extents[candidate] > extents[axis] {
                axis = candidate;
            }
        }
        axis
    }

    /// Select the corner furthest along a direction.
    pub fn support(&self, direction: FVector) -> FVector {
        std::array::from_fn(|axis| {
            if direction[axis] >= 0. {
                self.max[axis]
            } else {
                self.min[axis]
            }
        })
    }

    /// Clamp a point to the nearest location inside the AABB.
    pub fn closest_point(&self, point: FVector) -> FVector {
        std::array::from_fn(|axis| point[axis].clamp(self.min[axis], self.max[axis]))
    }

    /// Compute the signed distance from a point, negative when inside.
    pub fn signed_distance(&self, point: FVector) -> f64 {
        self.phi_with_normal(point).0
    }

    /// Compute the signed distance and outward normal for a point.
    pub fn phi_with_normal(&self, point: FVector) -> (f64, FVector) {
        let mut normal = [0.; 3];
        if self.contains_point(point) {
            let mut depth = f64::INFINITY;
            let mut axis = 0;
            for candidate in 0..3 {
                let distance = (point[candidate] - self.min[candidate])
                    .min(self.max[candidate] - point[candidate]);
                if distance < depth {
                    depth = distance;
                    axis = candidate;
                }
            }
            let to_min = point[axis] - self.min[axis];
            let to_max = self.max[axis] - point[axis];
            normal[axis] = if to_min < to_max { -1. } else { 1. };
            return (-depth, normal);
        }
        for axis in 0..3 {
            if point[axis] < self.min[axis] {
                normal[axis] = point[axis] - self.min[axis];
            } else if point[axis] > self.max[axis] {
                normal[axis] = point[axis] - self.max[axis];
            }
        }
        let distance = vector_length(normal);
        if distance <= f64::EPSILON {
            return (0., [1., 0., 0.]);
        }
        (distance, normal.map(|value| value / distance))
    }

    /// Intersect a finite ray with the AABB using slab clipping.
    pub fn raycast(&self, start: FVector, direction: FVector, length: f64) -> Option<FAABBRaycast> {
        if !finite(start) || !direction.iter().all(|value| value.is_finite()) {
            return None;
        }
        if !length.is_finite() || length < 0. {
            return None;
        }
        let magnitude = vector_length(direction);
        if !magnitude.is_finite() || magnitude <= f64::EPSILON {
            return None;
        }
        let dir = direction.map(|value| value / magnitude);
        self.raycast_normalized(start, dir, length)
    }

    /// Intersect a ray whose direction has already been normalized.
    pub(crate) fn raycast_normalized(
        &self,
        start: FVector,
        direction: FVector,
        length: f64,
    ) -> Option<FAABBRaycast> {
        if self.is_empty() {
            return None;
        }
        let mut entry: f64 = 0.;
        let mut exit: f64 = length;
        for axis in 0..3 {
            let low = self.min[axis] - start[axis];
            let high = self.max[axis] - start[axis];
            if direction[axis] == 0. {
                if low > 0. || high < 0. {
                    return None;
                }
                continue;
            }
            let inverse = 1. / direction[axis];
            let mut near = low * inverse;
            let mut far = high * inverse;
            if near > far {
                std::mem::swap(&mut near, &mut far);
            }
            entry = entry.max(near);
            exit = exit.min(far);
            if entry > exit {
                return None;
            }
        }
        Some(FAABBRaycast { entry, exit })
    }

    /// Produce the eight corners in bit-ordered x, y and z layout.
    pub fn sample_points(&self) -> [FVector; 8] {
        std::array::from_fn(|index| {
            std::array::from_fn(|axis| {
                if index & (1 << axis) == 0 {
                    self.min[axis]
                } else {
                    self.max[axis]
                }
            })
        })
    }

    /// Compute the diagonal inertia tensor of a solid box around its center.
    pub fn inertia_tensor(&self, mass: f64) -> [[f64; 3]; 3] {
        let [x, y, z] = self.extents();
        let factor = mass / 12.;
        [
            [factor * (y * y + z * z), 0., 0.],
            [0., factor * (x * x + z * z), 0.],
            [0., 0., factor * (x * x + y * y)],
        ]
    }
}

/// Sphere primitive used by broadphase queries and narrowphase distance tests.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FImplicitSphere3 {
    pub center: FVector,
    pub radius: f64,
}

impl FImplicitSphere3 {
    /// Construct a sphere, rejecting non-finite or negative radii.
    pub fn new(center: FVector, radius: f64) -> Result<Self, String> {
        if !finite(center) || !radius.is_finite() || radius < 0. {
            return Err(format!(
                "Invalid sphere center {center:?} or radius {radius}"
            ));
        }
        Ok(Self { center, radius })
    }

    /// Report whether a point lies inside or on the sphere.
    pub fn contains(&self, point: FVector) -> bool {
        let offset = subtract(point, self.center);
        vector_length(offset) <= self.radius
    }

    /// Compute the signed distance, negative when inside the sphere.
    pub fn signed_distance(&self, point: FVector) -> f64 {
        vector_length(subtract(point, self.center)) - self.radius
    }

    /// Compute the signed distance and outward normal for a point.
    pub fn phi_with_normal(&self, point: FVector) -> (f64, FVector) {
        let offset = subtract(point, self.center);
        let distance = vector_length(offset);
        if distance <= f64::EPSILON {
            return (-self.radius, [1., 0., 0.]);
        }
        (distance - self.radius, offset.map(|value| value / distance))
    }

    /// Select the sphere point furthest along a direction.
    pub fn support(&self, direction: FVector) -> Option<FVector> {
        let magnitude = vector_length(direction);
        if !magnitude.is_finite() || magnitude <= f64::EPSILON {
            return None;
        }
        Some(std::array::from_fn(|axis| {
            self.center[axis] + self.radius * direction[axis] / magnitude
        }))
    }

    /// Report whether the sphere overlaps an AABB.
    pub fn intersects_aabb(&self, bounds: &FAABB3) -> bool {
        let closest = bounds.closest_point(self.center);
        let offset = subtract(closest, self.center);
        vector_length(offset) <= self.radius
    }

    /// Intersect a finite ray with the sphere.
    pub fn raycast(&self, start: FVector, direction: FVector, range: f64) -> Option<FAABBRaycast> {
        if !finite(start) || !direction.iter().all(|value| value.is_finite()) {
            return None;
        }
        if !range.is_finite() || range < 0. {
            return None;
        }
        let magnitude = vector_length(direction);
        if !magnitude.is_finite() || magnitude <= f64::EPSILON {
            return None;
        }
        let dir = direction.map(|value| value / magnitude);
        let offset = subtract(start, self.center);
        let b = offset[0] * dir[0] + offset[1] * dir[1] + offset[2] * dir[2];
        let c = offset[0] * offset[0] + offset[1] * offset[1] + offset[2] * offset[2]
            - self.radius * self.radius;
        let discriminant = b * b - c;
        if discriminant < 0. {
            return None;
        }
        let root = discriminant.sqrt();
        let near = -b - root;
        let far = -b + root;
        if far < 0. || near > range {
            return None;
        }
        Some(FAABBRaycast {
            entry: near.max(0.),
            exit: far.min(range),
        })
    }

    /// Compute the axis-aligned bounds enclosing the sphere.
    pub fn to_aabb(&self) -> FAABB3 {
        FAABB3 {
            min: self.center.map(|value| value - self.radius),
            max: self.center.map(|value| value + self.radius),
        }
    }

    /// Compute the enclosed volume.
    pub fn volume(&self) -> f64 {
        4. / 3. * std::f64::consts::PI * self.radius.powi(3)
    }
}
