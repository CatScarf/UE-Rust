use ue_core::transform::{FQuat, FVector};

#[derive(Clone, Copy)]
pub(super) struct FLag {
    pub location: bool,
    pub rotation: bool,
    pub substep: bool,
    pub max_step: f64,
    pub speed: f64,
    pub rotation_speed: f64,
    pub limit: f64,
    previous: Option<(FVector, FVector)>,
}

impl Default for FLag {
    /// Initialize spring-arm damping independently for each camera.
    fn default() -> Self {
        Self {
            location: false,
            rotation: false,
            substep: true,
            max_step: 1. / 60.,
            speed: 10.,
            rotation_speed: 10.,
            limit: 0.,
            previous: None,
        }
    }
}

/// Interpolate along the short arc without introducing roll at the yaw wrap.
fn slerp(a: FQuat, b: FQuat, alpha: f64) -> FQuat {
    let dot = a.0.iter().zip(b.0).map(|(x, y)| x * y).sum::<f64>();
    let theta = dot.abs().min(1.).acos();
    let pair = if dot.abs() < 0.9999 {
        let inv = theta.sin().recip();
        [
            ((1. - alpha) * theta).sin() * inv,
            (alpha * theta).sin() * inv,
        ]
    } else {
        [1. - alpha, alpha]
    };
    let weight = if dot < 0. { -pair[1] } else { pair[1] };
    let q: [f64; 4] = std::array::from_fn(|i| a.0[i] * pair[0] + b.0[i] * weight);
    let norm = q.iter().map(|v| v * v).sum::<f64>().sqrt();
    FQuat(q.map(|v| v / norm))
}

impl FLag {
    /// Advance toward the linear or angular trajectory in bounded substeps.
    fn filter(
        &self,
        start: FVector,
        end: FVector,
        speed: f64,
        delta: f64,
        rotation: bool,
    ) -> FVector {
        if speed <= 0. {
            return end;
        }
        let mut current = start;
        let difference: FVector = std::array::from_fn(|i| {
            let d = end[i] - start[i];
            if rotation {
                (d + 180.).rem_euclid(360.) - 180.
            } else {
                d
            }
        });
        let step = if self.substep {
            self.max_step.max(1. / 200.).max(delta / 4096.)
        } else {
            delta
        };
        let mut time = 0.;
        while time < delta {
            let dt = (delta - time).min(step);
            time += dt;
            let goal = std::array::from_fn(|i| start[i] + difference[i] * (time / delta));
            let a = (dt * speed).min(1.);
            current = if rotation {
                slerp(FQuat::from_rotator(current), FQuat::from_rotator(goal), a).rotator()
            } else {
                std::array::from_fn(|i| current[i] + a * (goal[i] - current[i]))
            }
        }
        current
    }

    /// Retain the damped pivot before collision retracts the camera socket.
    pub fn update(&mut self, pivot: FVector, rotation: FVector, dt: f64) -> (FVector, FVector) {
        let (old, angles) = self.previous.unwrap_or((pivot, rotation));
        let next = if self.rotation {
            self.filter(angles, rotation, self.rotation_speed, dt, true)
        } else {
            rotation
        };
        let mut point = pivot;
        if self.location {
            point = self.filter(old, pivot, self.speed, dt, false);
            let distance = point
                .iter()
                .zip(pivot)
                .map(|(x, y)| (x - y) * (x - y))
                .sum::<f64>()
                .sqrt();
            if self.limit > 0. && distance > self.limit {
                point = std::array::from_fn(|i| {
                    pivot[i] + (point[i] - pivot[i]) * self.limit / distance
                });
            }
        }
        self.previous = Some((point, next));
        (point, next)
    }
}
