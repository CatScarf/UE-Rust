use ue_core::transform::FVector;

pub struct UBoxComponent {
    pub extent: FVector,
}

impl UBoxComponent {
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
