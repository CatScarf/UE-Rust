use std::f64::consts::{FRAC_1_PI, FRAC_PI_2, PI, SQRT_2, TAU};

/// Double-precision math constants matching UE 6 TMathUtilConstants<double>.
pub struct FMathd;

impl FMathd {
    pub const EPSILON: f64 = f64::EPSILON;
    pub const ZERO_TOLERANCE: f64 = 1.0e-8;
    pub const MAX_REAL: f64 = f64::MAX;
    pub const SAFE_LARGE_VALUE: f64 = f32::MAX as f64;
    pub const PI: f64 = PI;
    pub const FOUR_PI: f64 = 4.0 * PI;
    pub const TWO_PI: f64 = TAU;
    pub const HALF_PI: f64 = FRAC_PI_2;
    pub const INV_PI: f64 = FRAC_1_PI;
    pub const INV_TWO_PI: f64 = 1.0 / TAU;
    pub const DEG_TO_RAD: f64 = PI / 180.0;
    pub const RAD_TO_DEG: f64 = 180.0 / PI;
    pub const SQRT2: f64 = SQRT_2;
    pub const INV_SQRT2: f64 = 1.0 / SQRT_2;
    pub const SQRT3: f64 = 1.732_050_807_568_877_2;
    pub const INV_SQRT3: f64 = 1.0 / Self::SQRT3;

    /// Compute signed 2D cross product `a.x * b.y - a.y * b.x`.
    pub fn cross2(a: [f64; 2], b: [f64; 2]) -> f64 {
        a[0] * b[1] - a[1] * b[0]
    }

    /// Compute 2D dot product.
    pub fn dot2(a: [f64; 2], b: [f64; 2]) -> f64 {
        a[0] * b[0] + a[1] * b[1]
    }

    /// Subtract two 2D vectors.
    pub fn sub2(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
        [a[0] - b[0], a[1] - b[1]]
    }

    /// Add two 2D vectors.
    pub fn add2(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
        [a[0] + b[0], a[1] + b[1]]
    }

    /// Scale a 2D vector by `s`.
    pub fn scale2(v: [f64; 2], s: f64) -> [f64; 2] {
        [v[0] * s, v[1] * s]
    }

    /// Compute squared Euclidean length of a 2D vector.
    pub fn len_sq2(v: [f64; 2]) -> f64 {
        v[0] * v[0] + v[1] * v[1]
    }

    /// Compute 3D dot product `a . b`.
    pub fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
        a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
    }

    /// Compute 3D cross product `a x b`.
    pub fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    }

    /// Add two 3D vectors.
    pub fn add3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
        [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
    }

    /// Subtract two 3D vectors `a - b`.
    pub fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
        [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
    }

    /// Scale a 3D vector by `s`.
    pub fn scale3(v: [f64; 3], s: f64) -> [f64; 3] {
        [v[0] * s, v[1] * s, v[2] * s]
    }

    /// Linearly interpolate between 3D vectors `a` and `b`.
    pub fn lerp3(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
        let u = 1.0 - t;
        [
            a[0] * u + b[0] * t,
            a[1] * u + b[1] * t,
            a[2] * u + b[2] * t,
        ]
    }

    /// Compute squared Euclidean length of a 3D vector.
    pub fn len_sq3(v: [f64; 3]) -> f64 {
        Self::dot3(v, v)
    }

    /// Compute Euclidean length of a 3D vector.
    pub fn len3(v: [f64; 3]) -> f64 {
        Self::len_sq3(v).sqrt()
    }

    /// Compute squared distance between two 3D points.
    pub fn dist_sq3(a: [f64; 3], b: [f64; 3]) -> f64 {
        Self::len_sq3(Self::sub3(a, b))
    }

    /// Compute Euclidean distance between two 3D points.
    pub fn dist3(a: [f64; 3], b: [f64; 3]) -> f64 {
        Self::dist_sq3(a, b).sqrt()
    }

    /// Normalize a 3D vector, returning `[0, 0, 0]` when length is below `ZERO_TOLERANCE`.
    pub fn normalized3(v: [f64; 3]) -> [f64; 3] {
        let len = Self::len3(v);
        if len > Self::ZERO_TOLERANCE {
            Self::scale3(v, 1.0 / len)
        } else {
            [0.0; 3]
        }
    }

    /// Compute unit triangle normal `(b - a) x (c - a)` normalized.
    pub fn triangle_normal(a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> [f64; 3] {
        Self::normalized3(Self::cross3(Self::sub3(b, a), Self::sub3(c, a)))
    }

    /// Compute unsigned triangle area `0.5 * |(b - a) x (c - a)|`.
    pub fn triangle_area(a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> f64 {
        0.5 * Self::len3(Self::cross3(Self::sub3(b, a), Self::sub3(c, a)))
    }

    /// Compute unsigned angle in radians between two 3D vectors.
    pub fn angle_rad3(a: [f64; 3], b: [f64; 3]) -> f64 {
        let na = Self::normalized3(a);
        let nb = Self::normalized3(b);
        Self::dot3(na, nb).clamp(-1.0, 1.0).acos()
    }

    /// Construct two orthonormal tangent axes perpendicular to unit normal `n`.
    pub fn make_perp_vectors(n: [f64; 3]) -> ([f64; 3], [f64; 3]) {
        let axis = if n[0].abs() < 0.9 {
            [1.0, 0.0, 0.0]
        } else {
            [0.0, 1.0, 0.0]
        };
        let u = Self::normalized3(Self::cross3(n, axis));
        let v = Self::normalized3(Self::cross3(n, u));
        (u, v)
    }

    /// Evaluate smooth Hermite interpolation (`Wyvill` / cubic smoothstep) on `[0, 1]`.
    pub fn wyvill_falloff(d: f64, d_min: f64, d_max: f64) -> f64 {
        if d <= d_min {
            1.0
        } else if d >= d_max || (d_max - d_min).abs() <= Self::ZERO_TOLERANCE {
            0.0
        } else {
            let t = (d - d_min) / (d_max - d_min);
            let f = 1.0 - t * t;
            f * f * f
        }
    }
}

/// Axis-aligned 3D bounding box matching UE 6 FAxisAlignedBox3d.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FAxisAlignedBox3d {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

impl Default for FAxisAlignedBox3d {
    /// Construct an empty inverted bounding box.
    fn default() -> Self {
        Self::empty()
    }
}

impl FAxisAlignedBox3d {
    /// Construct an empty inverted bounding box.
    pub const fn empty() -> Self {
        Self {
            min: [f64::MAX; 3],
            max: [f64::MIN; 3],
        }
    }

    /// Construct a bounding box enclosing `[min, max]`.
    pub const fn new(min: [f64; 3], max: [f64; 3]) -> Self {
        Self { min, max }
    }

    /// Return true when `min <= max` along all three axes.
    pub fn is_empty(&self) -> bool {
        self.min[0] > self.max[0] || self.min[1] > self.max[1] || self.min[2] > self.max[2]
    }

    /// Expand this box to include `point`.
    pub fn contain(&mut self, point: [f64; 3]) {
        for c in 0..3 {
            self.min[c] = self.min[c].min(point[c]);
            self.max[c] = self.max[c].max(point[c]);
        }
    }

    /// Expand this box to include `other`.
    pub fn contain_box(&mut self, other: &Self) {
        if !other.is_empty() {
            self.contain(other.min);
            self.contain(other.max);
        }
    }

    /// Return the geometric center of the box.
    pub fn center(&self) -> [f64; 3] {
        [
            0.5 * (self.min[0] + self.max[0]),
            0.5 * (self.min[1] + self.max[1]),
            0.5 * (self.min[2] + self.max[2]),
        ]
    }

    /// Return the half-extents of the box along each axis.
    pub fn extents(&self) -> [f64; 3] {
        [
            0.5 * (self.max[0] - self.min[0]),
            0.5 * (self.max[1] - self.min[1]),
            0.5 * (self.max[2] - self.min[2]),
        ]
    }

    /// Return the full width, depth, height along each axis.
    pub fn diagonal(&self) -> [f64; 3] {
        FMathd::sub3(self.max, self.min)
    }

    /// Return the volume of the box, or `0.0` if empty.
    pub fn volume(&self) -> f64 {
        if self.is_empty() {
            0.0
        } else {
            let d = self.diagonal();
            d[0] * d[1] * d[2]
        }
    }

    /// Return true when `point` lies inside or on the boundary of the box.
    pub fn contains_point(&self, point: [f64; 3]) -> bool {
        point[0] >= self.min[0]
            && point[0] <= self.max[0]
            && point[1] >= self.min[1]
            && point[1] <= self.max[1]
            && point[2] >= self.min[2]
            && point[2] <= self.max[2]
    }

    /// Return true when `self` and `other` overlap along all three axes.
    pub fn intersects(&self, other: &Self) -> bool {
        !self.is_empty()
            && !other.is_empty()
            && self.min[0] <= other.max[0]
            && self.max[0] >= other.min[0]
            && self.min[1] <= other.max[1]
            && self.max[1] >= other.min[1]
            && self.min[2] <= other.max[2]
            && self.max[2] >= other.min[2]
    }
}
