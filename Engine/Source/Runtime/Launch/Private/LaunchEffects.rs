use niagara::{FNiagaraSystemInstance, UNiagaraSystem};
use std::{collections::BTreeMap, path::Path, sync::Arc};
use ue_core::{
    paths::FContentMounts,
    transform::{FQuat, FTransform},
};
use ue_engine::pawn::controller::FSystemSpawnRequest;

#[derive(Default)]
pub struct FNiagaraWorldManager {
    systems: BTreeMap<String, Arc<UNiagaraSystem>>,
    instances: Vec<(u32, FNiagaraSystemInstance)>,
    next_seed: u32,
    game_time: f64,
    parents: BTreeMap<u32, (i32, FTransform)>,
    pub ribbons: niagara::FRibbonBatches,
    pub sprites: BTreeMap<String, Vec<niagara::FParticle>>,
}

impl FNiagaraWorldManager {
    /// Resolve the package once per game session, sharing emitter data between live components.
    fn system(&mut self, content: &Path, name: &str) -> Result<Arc<UNiagaraSystem>, String> {
        if let Some(cached) = self.systems.get(name) {
            return Ok(cached.clone());
        }
        let mounts = FContentMounts::read(content).map_err(|e| format!("Effect mounts: {e}"))?;
        let path = mounts
            .resolve(name)
            .map_err(|e| format!("Effect path: {e}"))?
            .ok_or_else(|| format!("Missing effect {name}"))?;
        let bytes = std::fs::read(&path).map_err(|e| format!("Read {}: {e}", path.display()))?;
        let asset =
            Arc::new(UNiagaraSystem::read(&bytes).map_err(|e| format!("Load {name}: {e}"))?);
        self.systems.insert(name.into(), asset.clone());
        Ok(asset)
    }

    /// Advance existing instances before publishing this frame's new burst requests.
    pub fn tick(
        &mut self,
        content: &Path,
        requests: &[FSystemSpawnRequest],
        delta: f64,
    ) -> Result<(), String> {
        self.instances
            .retain_mut(|(_, instance)| instance.tick(delta));
        for request in requests {
            let system = self
                .system(content, &request.system)
                .map_err(|e| format!("Spawn {}: {e}", request.system))?;
            let transform = FTransform {
                translation: request.location,
                rotation: FQuat::from_rotator(request.rotation),
                scale: request.scale,
            };
            self.next_seed = self.next_seed.wrapping_add(1);
            self.instances.push((
                self.next_seed,
                FNiagaraSystemInstance::new(
                    system,
                    transform,
                    request.auto_activate,
                    request.auto_destroy,
                ),
            ));
        }
        self.collect(delta)
            .map_err(|e| format!("Player simulation: {e}"))
    }

    /// Follow linked scene components and start each attached system at its authored relative pose.
    pub fn tick_level(
        &mut self,
        content: &Path,
        level: &ue_engine::blueprint_generated_class::FLevelScriptRuntime<'_>,
        delta: f64,
    ) -> Result<(), String> {
        let parents = &mut self.parents;
        self.instances.retain_mut(|(seed, instance)| {
            if let Some(&(id, local)) = parents.get(seed) {
                let Some(parent) = level.component_transform(id) else {
                    parents.remove(seed);
                    return false;
                };
                instance.set_transform(parent.child(local, [false; 3]));
            }
            let keep = instance.tick(delta);
            if !keep {
                parents.remove(seed);
            }
            keep
        });
        for request in level.system_attachments() {
            let parent = level
                .component_transform(request.parent)
                .ok_or_else(|| format!("Missing system parent {}", request.parent))?;
            let pose = parent.child(request.local, [false; 3]);
            let system = self
                .system(content, &request.system)
                .map_err(|e| format!("Attached {}: {e}", request.system))?;
            self.next_seed = self
                .next_seed
                .checked_add(1)
                .ok_or("Niagara seed overflow")?;
            self.parents
                .insert(self.next_seed, (request.parent, request.local));
            self.instances.push((
                self.next_seed,
                FNiagaraSystemInstance::new(
                    system,
                    pose,
                    request.auto_activate,
                    request.auto_destroy,
                ),
            ));
        }
        self.collect(delta)
            .map_err(|e| format!("Level simulation: {e}"))?;
        for batch in level.sprite_batches() {
            if batch.particles.is_empty() {
                continue;
            }
            if batch.ribbon {
                let trail = batch
                    .particles
                    .iter()
                    .rev()
                    .map(|p| niagara::FRibbonPoint {
                        position: p.position,
                        width: p.size[0],
                        color: p.color,
                        time: p.age,
                    })
                    .collect();
                self.ribbons
                    .entry(batch.material.clone())
                    .or_default()
                    .push(trail);
            } else {
                let stream = self.sprites.entry(batch.material.clone()).or_default();
                stream.extend(batch.particles.iter().map(|p| niagara::FParticle {
                    id: p.id,
                    position: p.position,
                    velocity: p.velocity,
                    age: p.age,
                    lifetime: p.lifetime,
                    color: p.color,
                    size: p.size,
                    rotation: p.rotation,
                    velocity_aligned: batch.velocity_aligned,
                    atlas: p.atlas,
                    sub_image: p.sub_image,
                    dynamic: p.dynamic,
                    game_time: self.game_time as f32,
                }));
            }
        }
        Ok(())
    }

    /// Publish shared renderer streams only after simulation and event delivery.
    fn collect(&mut self, delta: f64) -> Result<(), String> {
        self.game_time += delta;
        self.ribbons.values_mut().for_each(Vec::clear);
        for batch in self.sprites.values_mut() {
            batch.clear()
        }
        for (seed, instance) in &mut self.instances {
            instance.update_bursts(*seed, &mut self.sprites, &mut self.ribbons);
            instance
                .sprites(*seed, delta as f32, &mut self.sprites)
                .map_err(|e| format!("Evaluate sprites: {e}"))?;
        }
        Ok(())
    }

    /// Collect active renderer batches without duplicating shared system data.
    pub fn particles(&self) -> impl Iterator<Item = niagara::FMeshParticle<'_>> {
        self.instances
            .iter()
            .flat_map(|(_, instance)| instance.particles())
    }

    /// Inspect the retained component count independently of the live particle count.
    pub fn component_count(&self) -> usize {
        self.instances.len()
    }
}
