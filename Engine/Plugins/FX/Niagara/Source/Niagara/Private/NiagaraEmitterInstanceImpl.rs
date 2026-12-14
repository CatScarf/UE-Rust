use crate::curve::FNiagaraDataInterfaceCurve as Curve;
use crate::parameters::FNiagaraParameterStore as Store;
use crate::stateless::simulation::FRandom;
use crate::{FParticle, FSystemAsset, Tag, UNiagaraStatelessEmitter};
use ue_core::transform::FTransform;

pub(crate) struct FNiagaraSpriteBurst {
    pub material: String,
    pub count: u32,
    pub time: f32,
    pub lifetime: [f32; 2],
    pub local_space: bool,
    size: [f32; 2],
    speed: [f32; 2],
    rotation: [f32; 2],
    mass: [f32; 2],
    radius: f32,
    surface: f32,
    color: [f32; 4],
    origin: [f32; 3],
    acceleration: [f32; 3],
    drag: f32,
    scale: Curve,
    alpha: Curve,
}

/// Resolve both ends of a randomized module input.
fn interval(store: &Store, key: &str) -> Result<[f32; 2], String> {
    let min = store
        .scalar(&format!("{key} Min"))
        .map_err(|e| format!("Lower bound: {e}"))?;
    let max = store
        .scalar(&format!("{key} Max"))
        .map_err(|e| format!("Upper bound: {e}"))?;
    if min > max {
        return Err(format!("Reversed interval {key}"));
    }
    Ok([min, max])
}

impl FNiagaraSpriteBurst {
    /// Compile a spherical CPU burst from its emitter, spawn and update scripts.
    pub fn read(
        asset: &FSystemAsset,
        v: &[Tag<'_>],
        label: &str,
        material: String,
    ) -> Result<Self, String> {
        let emitter = asset
            .parameters(v, "EmitterUpdateScriptProps")
            .map_err(|e| format!("Burst schedule: {e}"))?;
        let spawn = asset
            .parameters(v, "SpawnScriptProps")
            .map_err(|e| format!("Particle spawn: {e}"))?;
        let update = asset
            .parameters(v, "UpdateScriptProps")
            .map_err(|e| format!("Particle forces: {e}"))?;
        let script = asset
            .stage(v, "UpdateScriptProps")
            .map_err(|e| format!("Particle script: {e}"))?;
        let key = |field: &str| format!("Constants.{label}.{field}");
        let init = |field: &str| key(&format!("InitializeParticle.{field}"));
        let burst = |field: &str| key(&format!("SpawnBurst_Instantaneous.{field}"));
        let count = emitter
            .integer(&burst("Spawn Count"))
            .map_err(|e| format!("Spawn count: {e}"))?;
        let time = emitter
            .scalar(&burst("Spawn Time"))
            .map_err(|e| format!("Spawn time: {e}"))?;
        let chance = emitter
            .scalar(&burst("Spawn Probability"))
            .map_err(|e| format!("Spawn probability: {e}"))?;
        if !(0..=65536).contains(&count) || chance != 1. || time < 0. {
            return Err(format!("Unsupported burst {count} at {time} ({chance})"));
        }
        let lifetime = interval(&spawn, &init("Lifetime")).map_err(|e| format!("Lifetime: {e}"))?;
        let mass = interval(&spawn, &init("Mass")).map_err(|e| format!("Mass: {e}"))?;
        let radius = spawn
            .scalar(&key("ShapeLocation.Sphere Radius"))
            .map_err(|e| format!("Sphere: {e}"))?;
        let surface = spawn
            .scalar(&key("ShapeLocation.Sphere Surface Distribution"))
            .map_err(|e| format!("Distribution: {e}"))?;
        if lifetime[0] <= 0. || mass[0] <= 0. || radius < 0. || !(0.0..=1.0).contains(&surface) {
            return Err(format!("Invalid spawn bounds on {label}"));
        }
        let color = spawn
            .values(&init("Color"), "LinearColor")
            .map_err(|e| format!("Color: {e}"))?;
        let origin = spawn
            .values(&init("Position Offset"), "Vector3f")
            .map_err(|e| format!("Spawn position: {e}"))?;
        let speed = [
            spawn
                .scalar(&key("RandomRangeFloat.Minimum"))
                .map_err(|e| format!("Min speed: {e}"))?,
            spawn
                .scalar(&key("RandomRangeFloat.Maximum"))
                .map_err(|e| format!("Max speed: {e}"))?,
        ];
        let acceleration = update
            .values(&key("GravityForce.Gravity"), "Vector3f")
            .map_err(|e| format!("Gravity: {e}"))?;
        let drag = update
            .scalar(&key("Drag.Drag"))
            .map_err(|e| format!("Drag: {e}"))?;
        let local_space = crate::field(v, "bLocalSpace")
            .map_err(|e| format!("Local space: {e}"))?
            .flags
            & 16
            != 0;
        Ok(Self {
            material,
            count: count as u32,
            time,
            lifetime,
            local_space,
            mass,
            radius,
            surface,
            color,
            origin,
            speed,
            acceleration,
            drag,
            size: interval(&spawn, &init("Uniform Sprite Size"))
                .map_err(|e| format!("Sprite size: {e}"))?,
            rotation: interval(&spawn, &init("Sprite Rotation Angle"))
                .map_err(|e| format!("Sprite angle: {e}"))?,
            scale: Curve::read(asset, &script, "Emitter.Value.Scale Factor.FloatCurve")
                .map_err(|e| format!("Scale: {e}"))?,
            alpha: Curve::read(asset, &script, "Emitter.Scale Alpha.FloatCurve")
                .map_err(|e| format!("Alpha: {e}"))?,
        })
    }

    /// Sample stable per-particle attributes and integrate drag in simulation space.
    pub fn sample(&self, seed: u32, id: u32, age: f32, pose: FTransform) -> Option<FParticle> {
        let age = age - self.time;
        if age < 0. || age >= self.lifetime[1] {
            return None;
        }
        let random = FRandom { seed, id };
        let [life, mass, size, angle] = random.sample(0, 0);
        let range = |[lo, hi]: [f32; 2], t: f32| lo + t * (hi - lo);
        let lifetime = range(self.lifetime, life);
        if age >= lifetime {
            return None;
        }
        let [u, v, r, speed] = random.sample(1, 0);
        let z = 2. * u - 1.;
        let ring = (1. - z * z).max(0.).sqrt();
        let (s, c) = (v * std::f32::consts::TAU).sin_cos();
        let direction = [ring * c, ring * s, z];
        let distance = self.radius * (self.surface + (1. - self.surface) * r.cbrt());
        let speed = range(self.speed, speed);
        let velocity = direction.map(|x| x * speed);
        let drag = self.drag / range(self.mass, mass);
        let offset = UNiagaraStatelessEmitter::integrate(age, velocity, self.acceleration, drag);
        let position = std::array::from_fn(|i| {
            f64::from(self.origin[i] + direction[i] * distance + offset[i])
        });
        let position = if self.local_space {
            pose.rotation
                .rotate(std::array::from_fn(|i| position[i] * pose.scale[i]))
        } else {
            position
        };
        let position = std::array::from_fn(|i| (pose.translation[i] + position[i]) as f32);
        let t = age / lifetime;
        let mut color = self.color;
        color[3] *= self.alpha.sample(t);
        let velocity =
            std::array::from_fn(|i| velocity[i] + self.acceleration[i] * age - drag * offset[i]);
        Some(FParticle {
            id,
            age,
            lifetime,
            position,
            velocity,
            color,
            size: [range(self.size, size) * self.scale.sample(t); 2],
            rotation: range(self.rotation, angle),
            velocity_aligned: false,
            atlas: [1; 2],
            sub_image: 0.,
            dynamic: [0.; 4],
            game_time: age,
        })
    }
}
