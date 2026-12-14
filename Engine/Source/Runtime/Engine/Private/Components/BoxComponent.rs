use ue_core::transform::FVector;

pub struct UBoxComponent {
    pub extent: FVector,
}

impl UBoxComponent {
    /// Test the six face normals and nine edge cross products of two oriented boxes.
    pub(super) fn overlaps(
        &self,
        pose: ue_core::transform::FTransform,
        other: &Self,
        next: ue_core::transform::FTransform,
    ) -> bool {
        let basis = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
        let left = basis.map(|v| pose.rotation.rotate(v));
        let right = basis.map(|v| next.rotation.rotate(v));
        let delta = std::array::from_fn(|i| next.translation[i] - pose.translation[i]);
        let dot = |a: FVector, b: FVector| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let separated = |axis: FVector| {
            let radius = |basis: [FVector; 3], extent: FVector| {
                basis
                    .iter()
                    .zip(extent)
                    .map(|(&v, e)| dot(axis, v).abs() * e)
                    .sum::<f64>()
            };
            dot(delta, axis).abs() > radius(left, self.extent) + radius(right, other.extent)
        };
        if left.into_iter().chain(right).any(separated) {
            return false;
        }
        for a in left {
            for b in right {
                let axis = [
                    a[1] * b[2] - a[2] * b[1],
                    a[2] * b[0] - a[0] * b[2],
                    a[0] * b[1] - a[1] * b[0],
                ];
                if dot(axis, axis) > 1e-16 && separated(axis) {
                    return false;
                }
            }
        }
        true
    }

    /// Measure squared separation from the box in its rotated frame.
    fn distance_squared(&self, point: FVector) -> f64 {
        point
            .into_iter()
            .zip(self.extent)
            .map(|(p, e)| (p.abs() - e).max(0.).powi(2))
            .sum()
    }
    /// Minimize capsule-axis distance piecewise between crossings of the six box planes.
    pub(super) fn intersects_segment(
        &self,
        origin: FVector,
        axis: FVector,
        extent: f64,
        radius: f64,
    ) -> bool {
        if extent == 0. {
            return self.distance_squared(origin) <= radius * radius;
        }
        let mut cuts = [0.; 8];
        cuts[0] = -extent;
        cuts[1] = extent;
        let mut count = 2;
        for i in 0..3 {
            if axis[i].abs() <= f64::EPSILON {
                continue;
            }
            for side in [-self.extent[i], self.extent[i]] {
                let t = (side - origin[i]) / axis[i];
                if t > -extent && t < extent {
                    cuts[count] = t;
                    count += 1
                }
            }
        }
        cuts[..count].sort_unstable_by(f64::total_cmp);
        cuts[..count].windows(2).any(|pair| {
            let [a, b] = [pair[0], pair[1]];
            let mid = (a + b) * 0.5;
            let mut linear = 0.;
            let mut quadratic = 0.;
            for i in 0..3 {
                let sample = origin[i] + mid * axis[i];
                if sample.abs() > self.extent[i] {
                    let side = self.extent[i].copysign(sample);
                    linear += axis[i] * (origin[i] - side);
                    quadratic += axis[i] * axis[i];
                }
            }
            let t = if quadratic > 0. {
                (-linear / quadratic).clamp(a, b)
            } else {
                mid
            };
            self.distance_squared(std::array::from_fn(|i| origin[i] + axis[i] * t))
                <= radius * radius
        })
    }
}
