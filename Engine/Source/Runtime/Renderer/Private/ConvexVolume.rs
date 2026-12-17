type Vector = [f32; 3];

#[derive(Clone, Copy)]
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

pub(crate) struct FConvexVolume {
    planes: [FPlane; 5],
    far: Option<FPlane>,
    caster_planes: Vec<FPlane>,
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
            caster_planes: Vec::new(),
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

    /// Clip orthographic casters against both ends of the reversed depth interval.
    pub fn orthographic(matrix: [[f32; 4]; 4], origin: Vector) -> Self {
        let mut volume = Self::from_projection(matrix, origin);
        volume.far = Some(FPlane {
            normal: std::array::from_fn(|axis| matrix[axis][2]),
            distance: matrix[3][2],
        });
        volume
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

    /// Extrude the split frustum toward the sun by eliminating ray distance from its half spaces.
    pub fn restrict_casters(
        &mut self,
        view: &ue_engine::FSceneView,
        split: &rhi::FRHIShadowCascade,
        direction: Vector,
    ) {
        let r = view.rect;
        let [cx, cy] = view.center;
        let [x, y, z] = [view.right, view.up, view.forward];
        let side = |basis: Vector, focal: f32, sign: f32, edge: f32| FPlane {
            normal: std::array::from_fn(|i| sign * focal * basis[i] + edge * z[i]),
            distance: 0.,
        };
        let mut planes = [
            side(x, view.focal, 1., cx - r.min.x as f32),
            side(x, view.focal, -1., r.max.x as f32 - cx),
            side(y, view.focal_y(), -1., cy - r.min.y as f32),
            side(y, view.focal_y(), 1., r.max.y as f32 - cy),
            FPlane {
                normal: z,
                distance: -split.split_near,
            },
            FPlane {
                normal: z.map(|v| -v),
                distance: split.split_far,
            },
        ];
        let dot = |a: Vector, b: Vector| a.into_iter().zip(b).map(|(x, y)| x * y).sum::<f32>();
        let translation = std::array::from_fn(|i| self.origin[i] - view.origin[i]);
        for plane in &mut planes {
            plane.distance += dot(plane.normal, translation);
        }
        let rates = planes.map(|plane| dot(plane.normal, direction));
        for (end, rate) in planes.iter().zip(rates) {
            if rate > 0. {
                continue;
            }
            self.caster_planes.push(*end);
            if rate == 0. {
                continue;
            }
            for (start, speed) in planes.iter().zip(rates) {
                if speed <= 0. {
                    continue;
                }
                // The last exit must be no earlier than each possible entry along this ray.
                self.caster_planes.push(FPlane {
                    normal: std::array::from_fn(|i| end.normal[i] * speed - start.normal[i] * rate),
                    distance: end.distance * speed - start.distance * rate,
                });
            }
        }
    }

    /// Retain intersecting boxes so rasterization performs the final per-triangle clipping.
    pub fn intersects(&self, center: Vector, size: Vector) -> bool {
        let center = std::array::from_fn(|i| center[i] - self.origin[i]);
        let extent = size.map(|v| 0.5 * v.abs());
        !self
            .planes
            .iter()
            .chain(&self.far)
            .chain(&self.caster_planes)
            .any(|plane| plane.outside(center, extent))
    }
}
