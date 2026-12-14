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
        for batch in self.sprites.values_mut() {
            batch.clear()
        }
        for (seed, instance) in &self.instances {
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
