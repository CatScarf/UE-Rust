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
    spawn_pose: FTransform,
    trails: std::collections::BTreeMap<(usize, u32), Vec<crate::FRibbonPoint>>,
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
            spawn_pose: transform,
            trails: Default::default(),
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
            if self.system.bindings.alive(self.age as f32) {
                return true;
            }
            self.trails.clear();
            self.active = false;
            return !self.auto_destroy;
        }
        true
    }

    /// Update the component without moving existing world-space particles.
    pub fn set_transform(&mut self, pose: FTransform) {
        self.transform = pose;
    }

    /// Return the underlying Niagara system definition.
    pub fn system(&self) -> &Arc<UNiagaraSystem> {
        &self.system
    }

    /// Return the current component world transform.
    pub fn transform(&self) -> FTransform {
        self.transform
    }

    /// Return the accumulated simulation age in seconds.
    pub fn age(&self) -> f64 {
        self.age
    }

    /// Evaluate configured light renderers against live particles and append to `out`.
    pub fn gather_lights(
        &self,
        seed: u32,
        delta: f32,
        out: &mut crate::niagara_renderer_lights::FSimpleLightArray,
    ) -> Result<(), String> {
        if !self.active || self.system.light_renderers.is_empty() {
            return Ok(());
        }
        let mut by_mat = std::collections::BTreeMap::new();
        if !self.system.stateless.is_empty() {
            self.sprites(seed, delta, &mut by_mat)?;
        }
        let renderer = crate::niagara_renderer_lights::FNiagaraRendererLights::new();
        for props in &self.system.light_renderers {
            if props.source_mode
                == crate::niagara_light_renderer_properties::ENiagaraRendererSourceDataMode::Emitter
            {
                let mut r = renderer.clone();
                r.dynamic_data_render =
                    r.generate_dynamic_data(props, None, self.transform, self.transform, 0.0, 0);
                r.gather_simple_lights(out);
            } else {
                for particles in by_mat.values() {
                    let mut r = renderer.clone();
                    r.dynamic_data_render =
                        r.generate_from_particles(props, particles, self.transform, 0.0, 0);
                    r.gather_simple_lights(out);
                }
            }
        }
        Ok(())
    }

    /// Deliver live location events once per simulation tick, independent of view count.
    pub fn update_bursts(
        &mut self,
        seed: u32,
        sprites: &mut std::collections::BTreeMap<String, Vec<crate::FParticle>>,
        ribbons: &mut crate::FRibbonBatches,
    ) {
        if !self.active {
            return;
        }
        let age = self.age as f32;
        let bindings = &self.system.bindings;
        for (index, (source, burst)) in bindings.bursts.iter().enumerate() {
            let pose = if burst.local_space {
                self.transform
            } else {
                self.spawn_pose
            };
            let batch = sprites.entry(burst.material.clone()).or_default();
            for id in 0..burst.count {
                let Some(p) = burst.sample(seed.wrapping_add(index as u32), id, age, pose) else {
                    continue;
                };
                batch.push(p);
                for (slot, r) in bindings.receivers.iter().enumerate() {
                    if source != &r.source {
                        continue;
                    }
                    let trail = self.trails.entry((slot, id)).or_default();
                    if trail.last().is_none_or(|point| point.time < age) {
                        trail.push(crate::FRibbonPoint {
                            time: age,
                            position: p.position,
                            color: p.color,
                            width: r.width,
                        })
                    }
                }
            }
        }
        self.trails.retain(|&(slot, _), trail| {
            let r = &bindings.receivers[slot];
            let dead = trail.partition_point(|p| age - p.time >= r.lifetime);
            trail.drain(..dead);
            if trail.len() > 1 {
                ribbons
                    .entry(r.material.clone())
                    .or_default()
                    .push(trail.clone())
            }
            !trail.is_empty()
        })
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
