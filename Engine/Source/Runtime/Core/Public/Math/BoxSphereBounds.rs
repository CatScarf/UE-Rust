use crate::transform::FTransform;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FBoxSphereBounds {
    pub origin: [f64; 3],
    pub box_extent: [f64; 3],
    pub sphere_radius: f64,
}

/// Accumulate render bounds without adding the origin to the first source model.
#[derive(Default)]
pub struct FBoxSphereBoundsBuilder(Option<FBoxSphereBounds>);

impl FBoxSphereBoundsBuilder {
    /// Add a source model in build order.
    pub fn append(&mut self, next: FBoxSphereBounds) {
        self.0 = Some(match self.0 {
            Some(current) => current.union(next),
            None => next,
        });
    }
    /// Accumulate a transformed instance box using its world diagonal as the enclosing radius.
    pub fn append_transformed_box(&mut self, bounds: FBoxSphereBounds, transform: FTransform) {
        self.append(bounds.transformed_box(transform));
    }

    /// Distinguish empty input from a point at the origin.
    pub fn finish(self) -> Option<FBoxSphereBounds> {
        self.0
    }
}

impl FBoxSphereBounds {
    /// Enclose two spheres around the common box center and cap the radius by its diagonal.
    pub fn union(self, other: Self) -> Self {
        let low: [f64; 3] = std::array::from_fn(|i| {
            (self.origin[i] - self.box_extent[i]).min(other.origin[i] - other.box_extent[i])
        });
        let high: [f64; 3] = std::array::from_fn(|i| {
            (self.origin[i] + self.box_extent[i]).max(other.origin[i] + other.box_extent[i])
        });
        let origin = std::array::from_fn(|i| (low[i] + high[i]) * 0.5);
        let box_extent = std::array::from_fn(|i| (high[i] - low[i]) * 0.5);
        let radius = |bounds: Self| {
            let offset: [f64; 3] = std::array::from_fn(|i| origin[i] - bounds.origin[i]);
            Self::length(offset) + bounds.sphere_radius
        };
        Self {
            origin,
            box_extent,
            sphere_radius: Self::length(box_extent).min(radius(self).max(radius(other))),
        }
    }

    /// Measure a box diagonal or center displacement in local double precision.
    fn length([x, y, z]: [f64; 3]) -> f64 {
        (x * x + y * y + z * z).sqrt()
    }

    /// Recenter an asymmetric extension using the expanded box for its sphere.
    pub fn extended(self, negative: [f64; 3], positive: [f64; 3]) -> Result<Self, String> {
        if negative == [0.; 3] && positive == [0.; 3] {
            return Ok(self);
        }
        let min: [f64; 3] =
            std::array::from_fn(|i| self.origin[i] - self.box_extent[i] - negative[i]);
        let max: [f64; 3] =
            std::array::from_fn(|i| self.origin[i] + self.box_extent[i] + positive[i]);
        let origin = std::array::from_fn(|i| (min[i] + max[i]) * 0.5);
        let box_extent = std::array::from_fn(|i| (max[i] - min[i]) * 0.5);
        let sphere_radius = Self::length(box_extent);
        if !sphere_radius.is_finite()
            || !origin.iter().all(|v| v.is_finite())
            || box_extent.iter().any(|v| *v < 0.)
        {
            return Err(format!("Invalid extended box {min:?} to {max:?}"));
        }
        Ok(Self {
            origin,
            box_extent,
            sphere_radius,
        })
    }

    /// Cast the bounds before taking the corners for a single-precision derived-data task.
    pub fn mesh_data_box(self) -> [[f32; 3]; 2] {
        let center = self.origin.map(|v| v as f32);
        let extent = self.box_extent.map(|v| v as f32);
        [-1., 1.].map(|sign| std::array::from_fn(|i| center[i] + sign * extent[i]))
    }

    /// Enclose the points in a box and a concentric sphere.
    pub fn from_points(points: &[[f32; 3]]) -> Self {
        if points.is_empty() {
            return Self::default();
        }
        let mut min = [f32::MAX; 3];
        let mut max = [f32::MIN; 3];
        for point in points {
            for (axis, &v) in point.iter().enumerate() {
                min[axis] = min[axis].min(v);
                max[axis] = max[axis].max(v);
            }
        }
        let center: [f32; 3] = std::array::from_fn(|i| (min[i] + max[i]) * 0.5);
        let mut squared = 0f32;
        for point in points {
            let [x, y, z]: [f32; 3] = std::array::from_fn(|i| point[i] - center[i]);
            squared = squared.max(x * x + y * y + z * z);
        }
        Self {
            origin: center.map(f64::from),
            box_extent: std::array::from_fn(|i| f64::from((max[i] - min[i]) * 0.5)),
            sphere_radius: f64::from(squared.sqrt()),
        }
    }

    /// Rotate scaled extent axes and constrain the transformed radius to the new box.
    pub fn transform_by(self, transform: FTransform) -> Self {
        let mut extent = [0.; 3];
        let mut radius = [0f64; 3];
        for i in 0..3 {
            let mut row = [0.; 3];
            row[i] = transform.scale[i];
            for (axis, v) in transform.rotation.rotate(row).into_iter().enumerate() {
                extent[axis] += (self.box_extent[i] * v).abs();
                radius[axis] = v.mul_add(v, radius[axis]);
            }
        }
        let [x, y, z] = extent;
        let scale = radius[0].max(radius[1]).max(radius[2]).sqrt();
        Self {
            origin: transform.position(self.origin),
            box_extent: extent,
            sphere_radius: (scale * self.sphere_radius).min((x * x + y * y + z * z).sqrt()),
        }
    }

    /// Form a sphere after transforming the local box into world space.
    pub fn transformed_box(self, transform: FTransform) -> Self {
        let mut world = self.transform_by(transform);
        world.sphere_radius = Self::length(world.box_extent);
        world
    }

    /// Apply the component bounds scale about the world-space center.
    pub fn scaled(self, scale: f32) -> Self {
        Self {
            origin: self.origin,
            box_extent: self.box_extent.map(|v| v * f64::from(scale)),
            sphere_radius: self.sphere_radius * f64::from(scale),
        }
    }

    /// Return the minimum and maximum corners in single precision.
    pub fn render_bounds(self) -> [[f32; 3]; 2] {
        [-1., 1.].map(|sign| {
            std::array::from_fn(|axis| (self.origin[axis] + sign * self.box_extent[axis]) as f32)
        })
    }
}
