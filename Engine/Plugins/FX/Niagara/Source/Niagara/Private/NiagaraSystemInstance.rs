use super::UNiagaraSystem;
use std::sync::Arc;
use ue_core::transform::{FQuat, FTransform};

pub struct FMeshParticle<'a> {
    pub mesh: &'a str,
    pub transform: FTransform,
    pub color: [f32; 4],
    pub normalized_age: f32,
    pub count: usize,
}

pub struct FNiagaraSystemInstance {
    system: Arc<UNiagaraSystem>,
    transform: FTransform,
    age: f64,
    pub active: bool,
    pub auto_destroy: bool,
}

impl FNiagaraSystemInstance {
    /// Instantiate a system at the transform supplied by the Blueprint spawn call.
    pub fn new(
        system: Arc<UNiagaraSystem>,
        transform: FTransform,
        active: bool,
        auto_destroy: bool,
    ) -> Self {
        Self {
            system,
            transform,
            age: 0.,
            active,
            auto_destroy,
        }
    }

    /// Advance active emitters and report when an auto-destroy component can be reclaimed.
    pub fn tick(&mut self, delta: f64) -> bool {
        if !self.active {
            return true;
        }
        self.age += delta.max(0.);
        if self
            .system
            .emitters
            .iter()
            .all(|e| self.age >= f64::from(e.burst_time + e.lifetime))
            && !self
                .system
                .stateless
                .iter()
                .any(|e| e.alive(self.age as f32))
        {
            self.active = false;
            return !self.auto_destroy;
        }
        true
    }

    /// Evaluate lightweight emitters directly at the current instance time.
    pub fn sprites(
        &self,
        seed: u32,
        delta: f32,
        out: &mut std::collections::BTreeMap<String, Vec<crate::FParticle>>,
    ) -> Result<(), String> {
        if self.active {
            for (i, emitter) in self.system.stateless.iter().enumerate() {
                if !out.contains_key(&emitter.material) {
                    out.insert(emitter.material.clone(), Vec::new());
                }
                let particles = out
                    .get_mut(&emitter.material)
                    .ok_or("Missing emitter output")?;
                emitter
                    .simulate(
                        seed.wrapping_add(i as u32),
                        self.transform,
                        self.age as f32,
                        delta,
                        particles,
                    )
                    .map_err(|e| format!("Sprite emitter {i}: {e}"))?;
            }
        }
        Ok(())
    }

    /// Enumerate live particle batches with the renderer's mesh-space rotation, scale and pivot.
    pub fn particles(&self) -> impl Iterator<Item = FMeshParticle<'_>> {
        self.system.emitters.iter().flat_map(move |emitter| {
            let age = self.age - f64::from(emitter.burst_time);
            emitter.renderers.iter().filter_map(move |renderer| {
                if !self.active
                    || age < 0.
                    || age >= f64::from(emitter.lifetime)
                    || emitter.count == 0
                {
                    return None;
                }
                let rotation = FQuat::from_rotator(renderer.rotation);
                let pivot = rotation.rotate(std::array::from_fn(|i| {
                    renderer.pivot[i] * renderer.scale[i]
                }));
                let local = FTransform {
                    rotation,
                    translation: std::array::from_fn(|i| pivot[i] + f64::from(emitter.position[i])),
                    scale: renderer.scale,
                };
                Some(FMeshParticle {
                    mesh: &renderer.mesh,
                    transform: self.transform.child(local, [false; 3]),
                    color: emitter.color,
                    normalized_age: (age / f64::from(emitter.lifetime)) as f32,
                    count: emitter.count,
                })
            })
        })
    }
}
