use super::{FParticleLight, UParticleSystem, sprite::FSpriteEmitter};
use std::sync::Arc;
use ue_core::transform::FTransform;

#[derive(Clone, Copy)]
pub struct FSpriteParticle {
    pub id: u32,
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    pub size: [f32; 2],
    pub color: [f32; 4],
    pub age: f32,
    pub lifetime: f32,
    pub rotation: f32,
    pub atlas: [u16; 2],
    pub sub_image: f32,
    pub dynamic: [f32; 4],
    pub light: Option<FParticleLight>,
}

pub struct FSpriteBatch {
    pub material: String,
    pub ribbon: bool,
    pub velocity_aligned: bool,
    pub depth_collision: bool,
    pub particles: Vec<FSpriteParticle>,
}

struct FSpawn {
    id: u32,
    time: f64,
    lifetime: f32,
    origin: [f32; 3],
    velocity: [f32; 3],
    size: [f32; 3],
    spin: f32,
    orbit: Vec<super::orbit::FOrbitChainModuleInstancePayload>,
    dynamic: [f32; 4],
    rotation: f32,
}

#[derive(Default)]
struct FEmitterInstance {
    burst_cycle: usize,
    next_burst: usize,
    fractional: f64,
    serial: u32,
    seed: u32,
    live: Vec<FSpawn>,
}

pub struct FPlacedParticleSystem {
    template: Arc<UParticleSystem>,
    instances: Vec<FEmitterInstance>,
    pub batches: Vec<FSpriteBatch>,
    clock: f64,
    prior: Option<FTransform>,
}

struct FStep {
    emitting: bool,
    transform: FTransform,
    start: f64,
    end: f64,
    from: [f32; 3],
    to: [f32; 3],
    velocity: [f32; 3],
}

impl FSpawn {
    /// Evaluate a world-space particle or follow the current local emitter origin.
    fn evaluate(
        &mut self,
        e: &FSpriteEmitter,
        step: &FStep,
        random: &mut impl FnMut() -> f32,
    ) -> FSpriteParticle {
        let age = (step.end - self.time) as f32;
        let t = (age / self.lifetime).clamp(0., 1.);
        let mut position = std::array::from_fn(|i| {
            self.origin[i] + age * (self.velocity[i] + 0.5 * e.acceleration[i] * age)
        });
        let mut velocity = std::array::from_fn(|i| self.velocity[i] + age * e.acceleration[i]);
        let phase = (step.end % f64::from(e.duration)) as f32;
        let delta = (step.end - step.start.max(self.time)) as f32;
        if let Some(module) = &e.dynamic
            && delta > 0.
        {
            module.evaluate(&mut self.dynamic, velocity, phase, Some(t), random);
        }
        if !self.orbit.is_empty() {
            let offset = super::orbit::FOrbitChainModuleInstancePayload::advance(
                &e.orbit,
                &mut self.orbit,
                phase,
                t,
                delta,
                random,
            );
            for (v, d) in position.iter_mut().zip(offset) {
                *v += d
            }
        }
        if e.local {
            position = step
                .transform
                .position(position.map(f64::from))
                .map(|x| x as f32);
            velocity = step
                .transform
                .rotation
                .rotate(velocity.map(f64::from))
                .map(|x| x as f32);
        }
        let scale = e.size_scale.sample(t);
        let mut size = std::array::from_fn(|i| self.size[i] * scale[i]);
        if !e.velocity_aligned && !e.ribbon {
            size[1] = size[0]
        }
        if let Some((factor, limit)) = e.speed_size {
            let speed = velocity.iter().map(|v| v * v).sum::<f32>().sqrt();
            for i in 0..2 {
                size[i] *= (1. + speed * factor[i]).min(limit[i]);
            }
        }
        let [r, g, b] = e.color.sample(t);
        let [a] = e.alpha.sample(t);
        let color = [r, g, b, a];
        let light = e.light.as_ref().map(|light| {
            let tint = light.color.sample(t);
            let brightness = light.brightness.sample(t)[0];
            let radius = light.radius.sample(t)[0] * 0.5 * (size[0].abs() + size[1].abs());
            let exponent = if light.inverse_squared {
                -1.
            } else {
                light.exponent.sample(t)[0]
            };
            FParticleLight {
                position,
                radius,
                exponent,
                color: std::array::from_fn(|i| color[i] * tint[i] * brightness * a),
            }
        });
        FSpriteParticle {
            id: self.id,
            dynamic: self.dynamic,
            age,
            lifetime: self.lifetime,
            position,
            velocity,
            size,
            color,
            rotation: (self.rotation + self.spin * age) * 360.,
            atlas: e.atlas,
            sub_image: e.sub_image.as_ref().map_or(0., |curve| {
                let count = u32::from(e.atlas[0]) * u32::from(e.atlas[1]);
                let frame = curve.sample(t)[0].clamp(0., (count - 1) as f32);
                if e.interpolate { frame } else { frame.floor() }
            }),
            light,
        }
    }
}

impl FEmitterInstance {
    /// Sample each distribution once at birth, interpolating the parent between simulation steps.
    fn spawn(&mut self, e: &FSpriteEmitter, step: &FStep, time: f64) -> Result<(), String> {
        if self.live.len() >= 65536 {
            return Err("Sprite capacity exceeded".into());
        }
        let phase = (time % f64::from(e.duration)) as f32;
        let mut random = || super::modules::FParticleBurst::random(&mut self.seed);
        let [lifetime] = e.lifetime.spawn(phase, &mut random);
        if lifetime <= 0. {
            return Err(format!("Invalid particle lifetime {lifetime}"));
        }
        let size = e.size.spawn(phase, &mut random);
        let [rotation] = e.rotation.spawn(phase, &mut random);
        let offset = e.location.spawn(phase, &mut random);
        let [spin] = e.rotation_rate.spawn(phase, &mut random);
        let factor = e.inherit.spawn(phase, &mut random);
        let f = if step.end > step.start {
            ((time - step.start) / (step.end - step.start)) as f32
        } else {
            1.
        };
        let mut origin = if e.local {
            [0.; 3]
        } else {
            std::array::from_fn(|i| step.from[i] + f * (step.to[i] - step.from[i]))
        };
        let offset = if e.local {
            offset
        } else {
            step.transform
                .rotation
                .rotate(offset.map(f64::from))
                .map(|x| x as f32)
        };
        for (value, delta) in origin.iter_mut().zip(offset) {
            *value += delta
        }
        let mut velocity = std::array::from_fn(|i| step.velocity[i] * factor[i]);
        if let Some(sphere) = &e.sphere {
            let v: [f32; 3] =
                std::array::from_fn(|i| match (sphere.positive[i], sphere.negative[i]) {
                    (true, true) => random() * 2. - 1.,
                    (true, false) => random(),
                    (false, true) => -random(),
                    _ => 0.,
                });
            let len = v
                .iter()
                .map(|x| x * x)
                .sum::<f32>()
                .sqrt()
                .max(f32::EPSILON);
            let radius = sphere.radius.spawn(phase, &mut random)[0]
                / if sphere.surface { len } else { len.max(1.) };
            let speed = sphere.speed.spawn(phase, &mut random)[0];
            let center = sphere.center.spawn(phase, &mut random);
            for i in 0..3 {
                origin[i] += center[i] + v[i] * radius;
                velocity[i] += v[i] * radius * speed;
            }
        }
        self.serial = self.serial.wrapping_add(1);
        let orbit = e
            .orbit
            .iter()
            .map(|module| module.spawn(phase, &mut random))
            .collect();
        let mut dynamic = [0.; 4];
        if let Some(module) = &e.dynamic {
            module.evaluate(&mut dynamic, velocity, phase, None, &mut random)
        }
        self.live.push(FSpawn {
            orbit,
            dynamic,
            id: self.serial,
            time,
            lifetime,
            origin,
            velocity,
            size,
            spin,
            rotation,
        });
        Ok(())
    }

    /// Advance continuous and burst schedules across every crossed emitter loop.
    fn tick(
        &mut self,
        e: &FSpriteEmitter,
        step: &FStep,
        out: &mut Vec<FSpriteParticle>,
    ) -> Result<(), String> {
        if !step.emitting && e.kill_on_deactivate {
            self.live.clear();
            out.clear();
            return Ok(());
        }
        let duration = f64::from(e.duration);
        if (step.end - step.start) / duration > 4096. {
            return Err("Excessive emitter loop count".into());
        }
        if step.emitting && e.initial && self.serial == 0 {
            self.spawn(e, step, step.start)
                .map_err(|err| format!("Initial ribbon point: {err}"))?
        }
        for cycle in
            (step.start / duration).floor() as usize..=(step.end / duration).floor() as usize
        {
            if !step.emitting || (e.loops != 0 && cycle >= e.loops) {
                break;
            }
            let start = cycle as f64 * duration;
            let lower = step.start.max(start);
            let upper = step.end.min(start + duration);
            if self.burst_cycle != cycle {
                self.burst_cycle = cycle;
                self.next_burst = 0;
            }
            while let Some(burst) = e.bursts.get(self.next_burst) {
                let time = start + f64::from(burst.time);
                if time > upper {
                    break;
                }
                self.next_burst += 1;
                if time < lower {
                    continue;
                }
                let count = burst
                    .sample(&e.burst_scale, &mut self.seed)
                    .map_err(|err| format!("Sprite count: {err}"))?;
                for _ in 0..count {
                    self.spawn(e, step, time)
                        .map_err(|err| format!("Sprite burst: {err}"))?;
                }
            }
            if upper <= lower {
                continue;
            }
            let phase = (lower - start) as f32;
            let rate = f64::from(e.rate.sample(phase)[0] * e.rate_scale.sample(phase)[0]);
            if !rate.is_finite() || rate < 0. {
                return Err(format!("Invalid rate {rate}"));
            }
            let amount = self.fractional + (upper - lower) * rate;
            if amount > 65536. {
                return Err("Excessive sprite rate".into());
            }
            for n in 1..=amount.floor() as u32 {
                let time = lower + (f64::from(n) - self.fractional) / rate;
                self.spawn(e, step, time)
                    .map_err(|err| format!("Rate spawn {n}: {err}"))?
            }
            self.fractional = amount.fract();
        }
        self.live
            .retain(|p| step.end - p.time < f64::from(p.lifetime));
        out.clear();
        let mut random = || super::modules::FParticleBurst::random(&mut self.seed);
        out.extend(
            self.live
                .iter_mut()
                .map(|p| p.evaluate(e, step, &mut random)),
        );
        Ok(())
    }
}

impl FPlacedParticleSystem {
    /// Share immutable module data while isolating per-component spawn histories.
    pub fn new(template: Arc<UParticleSystem>, seed: u32) -> Self {
        let instances = template
            .sprites
            .iter()
            .enumerate()
            .map(|(i, _)| FEmitterInstance {
                seed: seed.wrapping_add(i as u32),
                ..Default::default()
            })
            .collect();
        let batches = template
            .sprites
            .iter()
            .map(|e| FSpriteBatch {
                material: e.material.clone(),
                ribbon: e.ribbon,
                velocity_aligned: e.velocity_aligned,
                depth_collision: e.collision,
                particles: Vec::new(),
            })
            .collect();
        Self {
            template,
            instances,
            batches,
            clock: 0.,
            prior: None,
        }
    }

    /// Keep finite systems alive through their final loop and particle lifetime.
    pub(super) fn completed(&self, emitting: bool) -> bool {
        self.template
            .sprites
            .iter()
            .zip(&self.instances)
            .all(|(e, instance)| {
                (!emitting
                    || (e.loops != 0 && self.clock >= f64::from(e.duration) * e.loops as f64))
                    && instance.live.is_empty()
            })
    }

    /// Simulate after component movement so velocity inheritance sees the current frame.
    pub fn tick(&mut self, delta: f32, pose: FTransform) -> Result<(), String> {
        self.advance(delta, pose, true)
            .map_err(|e| format!("Simulate active emitters: {e}"))
    }

    /// Let deactivated emitters finish their living particles without spawning more.
    pub(crate) fn advance(
        &mut self,
        delta: f32,
        pose: FTransform,
        emitting: bool,
    ) -> Result<(), String> {
        if !delta.is_finite() || delta < 0. {
            return Err(format!("Invalid effect delta {delta}"));
        }
        let from = self.prior.unwrap_or(pose).translation.map(|x| x as f32);
        let to = pose.translation.map(|x| x as f32);
        let velocity = if delta > 0. {
            std::array::from_fn(|i| (to[i] - from[i]) / delta)
        } else {
            [0.; 3]
        };
        let step = FStep {
            emitting,
            transform: pose,
            start: self.clock,
            end: self.clock + f64::from(delta),
            from,
            to,
            velocity,
        };
        for ((instance, template), batch) in self
            .instances
            .iter_mut()
            .zip(&self.template.sprites)
            .zip(&mut self.batches)
        {
            instance
                .tick(template, &step, &mut batch.particles)
                .map_err(|e| format!("Emitter {}: {e}", batch.material))?
        }
        self.clock = step.end;
        self.prior = Some(pose);
        Ok(())
    }
}
