use super::{UParticleEmitter, UParticleSystem};
use crate::blueprint_generated_class::FParticleSystemSpawn;
use std::sync::Arc;
use ue_core::transform::{FQuat, FTransform};

#[derive(Clone, Copy)]
pub struct FParticleLight {
    pub position: [f32; 3],
    pub color: [f32; 3],
    pub radius: f32,
    pub exponent: f32,
}

#[derive(Clone)]
pub struct FMeshParticle {
    pub system: u64,
    pub render_data: Arc<super::FParticleMeshRenderData>,
    pub mesh: Arc<str>,
    pub material: Arc<str>,
    pub pose: FTransform,
    pub color: [f32; 4],
    pub relative_time: f32,
    pub light: Option<FParticleLight>,
}

#[derive(Clone)]
struct FBaseParticle {
    born: f64,
    origin: FTransform,
    lifetime: f32,
    size: [f32; 3],
    rotation: FQuat,
}

impl FBaseParticle {
    /// Instantiate a mesh particle in Cascade's roll, pitch, yaw turn units.
    fn new(
        emitter: &UParticleEmitter,
        born: f64,
        phase: f32,
        origin: FTransform,
    ) -> Result<Self, String> {
        let [lifetime] = emitter.lifetime.sample(phase);
        let size = emitter.size.sample(phase);
        let [roll, pitch, yaw] = emitter.rotation.sample(phase);
        if !lifetime.is_finite() || lifetime <= 0. {
            return Err(format!("Invalid lifetime {lifetime}"));
        }
        let rotation = FQuat::from_rotator([pitch, yaw, roll].map(|turns| 360. * f64::from(turns)));
        Ok(Self {
            born,
            origin,
            lifetime,
            size,
            rotation,
        })
    }
    /// Evaluate normalized particle age without accumulating per-frame rounding error.
    fn age(&self, now: f64) -> f32 {
        ((now - self.born) / f64::from(self.lifetime)).clamp(0., 1.) as f32
    }
    /// Apply size, color and light modules to a single live mesh particle.
    fn evaluate(
        &self,
        instance: &FParticleEmitterInstance,
        emitter: &UParticleEmitter,
        now: f64,
        request: &FParticleSystemSpawn,
    ) -> Result<FMeshParticle, String> {
        let age = self.age(now);
        let multiplier = emitter.size_over_life.sample(age);
        let scale = std::array::from_fn(|i| f64::from(self.size[i] * multiplier[i]));
        let parent = if emitter.local {
            request.transform
        } else {
            self.origin
        };
        let pose = parent.child(
            FTransform {
                translation: [0.; 3],
                scale,
                rotation: self.rotation,
            },
            [false; 3],
        );
        let [r, g, b] = emitter.color.sample(age);
        let [opacity] = emitter.alpha.sample(age);
        let color = [r, g, b, opacity.clamp(0., 1.)];
        if !color.iter().all(|v| v.is_finite()) || !pose.scale.iter().all(|v| v.is_finite()) {
            return Err(format!("Invalid particle sample at {age}"));
        }
        let light = emitter.light.as_ref().and_then(|module| {
            let phase = (now % f64::from(emitter.duration)) as f32;
            let [radius_scale] = module.radius.sample(phase);
            let radius = (pose.scale[0].abs() + pose.scale[1].abs()) as f32 * 0.5 * radius_scale;
            let tint = module.color.sample(age);
            let [brightness] = module.brightness.sample(age);
            let radiance = std::array::from_fn(|i| color[i] * tint[i] * brightness * color[3]);
            let exponent = if module.inverse_squared {
                -1.
            } else {
                module.exponent.sample(phase)[0].max(0.)
            };
            (radius > 0. && radiance.iter().any(|v| *v > 0.)).then_some(FParticleLight {
                position: pose.translation.map(|v| v as f32),
                color: radiance,
                radius,
                exponent,
            })
        });
        Ok(FMeshParticle {
            system: request.serial,
            render_data: instance.render_data.clone(),
            mesh: instance.mesh.clone(),
            material: instance.material.clone(),
            pose,
            color,
            relative_time: age,
            light,
        })
    }
}

struct FParticleEmitterInstance {
    render_data: Arc<super::FParticleMeshRenderData>,
    mesh: Arc<str>,
    material: Arc<str>,
    particles: Vec<FBaseParticle>,
    cycle: usize,
    cursor: usize,
    seed: u32,
}

impl FParticleEmitterInstance {
    /// Retain stable mesh and material handles across updates.
    fn new(
        emitter: &UParticleEmitter,
        render_data: &Arc<super::FParticleMeshRenderData>,
        seed: u32,
    ) -> Self {
        Self {
            render_data: render_data.clone(),
            mesh: emitter.mesh.as_str().into(),
            material: emitter.material.as_str().into(),
            particles: Vec::new(),
            cycle: 0,
            cursor: 0,
            seed,
        }
    }
    /// Advance the ordered burst cursor, including exact frame boundaries once.
    fn advance(
        &mut self,
        emitter: &UParticleEmitter,
        now: f64,
        origin: FTransform,
        emitting: bool,
    ) -> Result<bool, String> {
        self.particles.retain(|p| p.age(now) < 1.);
        if !emitting {
            if emitter.kill_on_deactivate {
                self.particles.clear()
            }
            return Ok(!self.particles.is_empty());
        }
        let duration = f64::from(emitter.duration);
        let mut iterations = 0;
        while !emitter.bursts.is_empty() && (emitter.loops == 0 || self.cycle < emitter.loops) {
            let burst = &emitter.bursts[self.cursor];
            let phase = burst.time;
            let born = self.cycle as f64 * duration + f64::from(phase);
            if born > now {
                break;
            }
            iterations += 1;
            if iterations > 65536 {
                return Err("Particle burst update budget exceeded".into());
            }
            let count = burst
                .sample(&emitter.burst_scale, &mut self.seed)
                .map_err(|e| format!("Mesh count: {e}"))?;
            if count > 0 {
                let particle = FBaseParticle::new(emitter, born, phase, origin)
                    .map_err(|e| format!("Burst {}: {e}", self.cursor))?;
                if particle.age(now) < 1. {
                    if self.particles.len() + count > 65536 {
                        return Err("Active mesh particle budget exceeded".into());
                    }
                    self.particles.extend(std::iter::repeat_n(particle, count))
                }
            }
            self.cursor += 1;
            if self.cursor == emitter.bursts.len() {
                self.cursor = 0;
                self.cycle = self.cycle.checked_add(1).ok_or("Particle cycle overflow")?;
            }
        }
        Ok(!self.particles.is_empty()
            || emitter.loops == 0
            || now < duration * emitter.loops as f64)
    }
}

pub(super) struct UParticleSystemComponent {
    template: Arc<UParticleSystem>,
    request: FParticleSystemSpawn,
    age: f64,
    emitters: Vec<FParticleEmitterInstance>,
    sprites: super::FPlacedParticleSystem,
    finished: bool,
    suppressed: bool,
}

impl UParticleSystemComponent {
    /// Allocate an independent simulation for a spawned template.
    pub fn new(template: Arc<UParticleSystem>, request: FParticleSystemSpawn) -> Self {
        let emitters = template
            .emitters
            .iter()
            .zip(&template.render_data)
            .enumerate()
            .map(|(i, (emitter, data))| {
                FParticleEmitterInstance::new(
                    emitter,
                    data,
                    (request.serial as u32).wrapping_add(i as u32),
                )
            })
            .collect();
        Self {
            sprites: super::FPlacedParticleSystem::new(template.clone(), request.serial as u32),
            template,
            request,
            age: 0.,
            emitters,
            finished: false,
            suppressed: false,
        }
    }
    /// Return the stable handle assigned by the owning script runtime.
    pub fn serial(&self) -> u64 {
        self.request.serial
    }
    /// Borrow this component's current render data.
    pub fn batches(&self) -> &[super::FSpriteBatch] {
        &self.sprites.batches
    }
    /// Report whether the component can spawn particles on the next simulation step.
    pub fn emitting(&self) -> bool {
        self.request.auto_activate && !self.suppressed && !self.finished
    }

    /// Stop spawning while retaining living particles, or restart the template on activation.
    pub fn activate(&mut self, enabled: bool, reset: bool) {
        if !enabled {
            self.suppressed = true;
        } else if reset || !self.emitting() {
            let mut request = self.request.clone();
            request.auto_activate = true;
            *self = Self::new(self.template.clone(), request);
        }
    }

    /// Return the world pose for script-side component transform updates.
    pub fn transform(&mut self) -> &mut FTransform {
        &mut self.request.transform
    }

    /// Honor auto-destroy only after the final burst has drained.
    pub fn expired(&self) -> bool {
        self.finished && self.request.auto_destroy
    }
    /// Update all enabled emitters and append their current scene data.
    pub fn tick(&mut self, dt: f32, out: &mut Vec<FMeshParticle>) -> Result<(), String> {
        if self.finished || !self.request.auto_activate {
            return Ok(());
        }
        self.age += f64::from(dt);
        let emitting = self.emitting();
        self.sprites
            .advance(dt, self.request.transform, emitting)
            .map_err(|e| format!("Transient sprites {}: {e}", self.request.system))?;
        let mut active = !self.sprites.completed(emitting);
        for (index, (instance, emitter)) in self
            .emitters
            .iter_mut()
            .zip(&self.template.emitters)
            .enumerate()
        {
            active |= instance
                .advance(emitter, self.age, self.request.transform, emitting)
                .map_err(|e| format!("Advance emitter {index}: {e}"))?;
            for p in &instance.particles {
                out.push(
                    p.evaluate(instance, emitter, self.age, &self.request)
                        .map_err(|e| format!("Evaluate emitter {index}: {e}"))?,
                )
            }
        }
        self.finished = !active;
        Ok(())
    }
}
