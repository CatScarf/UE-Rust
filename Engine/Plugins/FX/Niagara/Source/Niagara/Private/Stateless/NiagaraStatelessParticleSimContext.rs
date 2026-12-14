use super::{UNiagaraStatelessEmitter, distribution::lookup};
use ue_core::transform::FTransform;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FParticle {
    pub id: u32,
    pub age: f32,
    pub lifetime: f32,
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    pub color: [f32; 4],
    pub size: [f32; 2],
    pub rotation: f32,
    pub velocity_aligned: bool,
    pub atlas: [u16; 2],
    pub sub_image: f32,
    pub dynamic: [f32; 4],
    pub game_time: f32,
}

pub(crate) struct FRandom {
    pub(crate) seed: u32,
    pub(crate) id: u32,
}

impl FRandom {
    /// Evaluate the four-lane PCG permutation using Niagara's emitter, particle and module keys.
    pub(crate) fn sample(&self, module: u32, call: u32) -> [f32; 4] {
        let key = [
            7123_u32.wrapping_add(call),
            self.seed,
            3581_u32.wrapping_add(self.id),
            6405_u32.wrapping_add(module),
        ];
        let mut state = key.map(|x| x.wrapping_mul(1664525).wrapping_add(1013904223));
        for round in 0..2 {
            for (i, a, b) in [(0, 1, 3), (1, 2, 0), (2, 0, 1), (3, 1, 2)] {
                state[i] = state[i].wrapping_add(state[a].wrapping_mul(state[b]));
            }
            if round == 0 {
                state = state.map(|x| x ^ (x >> 16))
            }
        }
        state.map(|x| (x >> 8) as f32 / 16777216.)
    }

    /// Generate a normalized direction for spherical shape locations.
    fn direction(&self, module: u32) -> [f32; 3] {
        let [x, y, z, _] = self.sample(module, 0);
        let v = [x - 0.5, y - 0.5, z - 0.5];
        let length = v.iter().map(|x| x * x).sum::<f32>();
        if length < 0.0001 {
            [0.; 3]
        } else {
            v.map(|x| x / length.sqrt())
        }
    }
}

impl UNiagaraStatelessEmitter {
    /// Report whether a loop or any particles from a completed burst can still contribute.
    pub fn alive(&self, age: f32) -> bool {
        age < self.spawn.end(self.lifetime.max[0])
    }

    /// Solve the drag equation at an absolute age without retaining per-frame simulation state.
    pub(crate) fn integrate(
        age: f32,
        velocity: [f32; 3],
        acceleration: [f32; 3],
        drag: f32,
    ) -> [f32; 3] {
        if drag <= 0.0001 {
            return std::array::from_fn(|k| age * (velocity[k] + 0.5 * acceleration[k] * age));
        }
        let weight = -(-age * drag).exp_m1() / drag;
        std::array::from_fn(|k| {
            let limit = acceleration[k] / drag;
            (velocity[k] - limit) * weight + limit * age
        })
    }

    /// Evaluate a local cone and rotate the resulting velocity into the simulation frame.
    fn initial_velocity(&self, r: &FRandom, origin: FTransform) -> [f32; 3] {
        let theta = self.inner + (self.angle - self.inner) * r.sample(self.solve, 5)[0];
        let phi = std::f32::consts::TAU * r.sample(self.solve, 6)[0];
        let (s, c) = theta.sin_cos();
        let (x, y) = phi.sin_cos();
        let speed = self.speed.sample(r.sample(self.solve, 7))[0];
        let v = [s * x, s * y, c].map(|v| f64::from(v * speed));
        origin
            .rotation
            .rotate(self.rotation.rotate(v))
            .map(|n| n as f32)
    }

    /// Reconstruct one particle from its global spawn index, including previous-frame velocity.
    fn particle(&self, r: FRandom, origin: FTransform, age: f32, delta: f32) -> Option<FParticle> {
        let lifetime = self.lifetime.sample(r.sample(0, 0))[0];
        if age >= lifetime {
            return None;
        }
        let radius = self.radius.sample(r.sample(self.shape, 1))[0];
        let offset = r.direction(self.shape).map(|x| f64::from(x * radius));
        let anchor = origin.position(offset);
        let initial = self.initial_velocity(&r, origin);
        let drag = self.drag.sample(r.sample(self.solve, 1))[0];
        let gravity = self.gravity.sample(r.sample(self.solve, 41));
        let now = Self::integrate(age.max(0.0001), initial, gravity, drag);
        let prev = Self::integrate((age - delta).max(0.), initial, gravity, drag);
        let velocity = if delta > 0. {
            std::array::from_fn(|k| (now[k] - prev[k]) / delta)
        } else {
            initial
        };
        let mut size = self.size.sample(r.sample(self.initialize, 3));
        if let Some(scale) = &self.speed_size {
            let fraction = velocity.iter().map(|x| x * x).sum::<f32>() / scale.threshold.powi(2);
            let [t] = lookup(&scale.curve, fraction);
            for (k, v) in size.iter_mut().enumerate() {
                *v *= scale.min[k] + t * (scale.max[k] - scale.min[k]);
            }
        }
        Some(FParticle {
            id: r.id,
            age,
            lifetime,
            position: std::array::from_fn(|k| anchor[k] as f32 + now[k]),
            velocity,
            size,
            color: lookup(&self.colors, age / lifetime),
            velocity_aligned: self.velocity_aligned,
            atlas: [1; 2],
            sub_image: 0.,
            dynamic: [0.; 4],
            game_time: age,
            rotation: self.spin.sample(r.sample(self.initialize, 4))[0],
        })
    }

    /// Append only live particles, preserving emitter-relative unique IDs across loop boundaries.
    pub fn simulate(
        &self,
        seed: u32,
        origin: FTransform,
        age: f32,
        delta: f32,
        out: &mut Vec<FParticle>,
    ) -> Result<(), String> {
        if !delta.is_finite() || delta < 0. {
            return Err("Invalid simulation delta".into());
        }
        self.spawn
            .visit(age, self.lifetime.max[0], |id, elapsed| {
                if let Some(particle) = self.particle(FRandom { seed, id }, origin, elapsed, delta)
                {
                    out.push(particle)
                }
            })
            .map_err(|e| format!("Evaluate spawn window: {e}"))
    }
}
