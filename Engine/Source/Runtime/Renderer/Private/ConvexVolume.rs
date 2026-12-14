type Vector = [f32; 3];

struct FPlane {
    normal: Vector,
    distance: f32,
}

impl FPlane {
    /// Project the AABB onto the half-space normal with a conservative floating-point margin.
    fn outside(&self, center: Vector, extent: Vector) -> bool {
        let mut upper = self.distance;
        let mut magnitude = self.distance.abs();
        for i in 0..3 {
            let origin = center[i] * self.normal[i];
            let radius = extent[i] * self.normal[i].abs();
            upper += origin + radius;
            magnitude += origin.abs() + radius;
        }
        upper < -16. * f32::EPSILON * magnitude
    }
}

pub(super) struct FConvexVolume {
    planes: [FPlane; 5],
    far: Option<FPlane>,
    origin: Vector,
}

impl FConvexVolume {
    /// Extract side and near planes from the translated infinite reversed-Z projection.
    pub fn from_projection(m: [[f32; 4]; 4], origin: Vector) -> Self {
        let plane = |column: usize, sign: f32| {
            let value = |i: usize| m[i][3] + sign * m[i][column];
            FPlane {
                normal: std::array::from_fn(value),
                distance: value(3),
            }
        };
        Self {
            far: None,
            planes: [
                plane(0, 1.),
                plane(0, -1.),
                plane(1, 1.),
                plane(1, -1.),
                plane(2, -1.),
            ],
            origin,
        }
    }

    /// Limit shadow casters to the forward distance where the light still contributes.
    pub fn light_projection(matrix: [[f32; 4]; 4], origin: Vector, radius: f32) -> Self {
        let mut volume = Self::from_projection(matrix, origin);
        volume.far = Some(FPlane {
            normal: std::array::from_fn(|i| -matrix[i][3]),
            distance: radius - matrix[3][3],
        });
        volume
    }

    /// Retain intersecting boxes so rasterization performs the final per-triangle clipping.
    pub fn intersects(&self, center: Vector, size: Vector) -> bool {
        let center = std::array::from_fn(|i| center[i] - self.origin[i]);
        let extent = size.map(|v| 0.5 * v.abs());
        !self
            .planes
            .iter()
            .chain(&self.far)
            .any(|plane| plane.outside(center, extent))
    }
}
