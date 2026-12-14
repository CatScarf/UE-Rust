use super::{FLevelScriptBindings, FLevelScriptRuntime};
use crate::particle_system::{FPlacedParticleSystem, FSpriteBatch};
use core_uobject::{
    frame::{FGeneratedClassData, Value},
    property::FPropertyTag,
};

impl FLevelScriptBindings {
    /// Resolve a component's Cascade system from the most-derived construction template.
    pub(super) fn particle_template(
        layers: &[FGeneratedClassData],
        name: &str,
    ) -> Result<Option<(String, bool)>, String> {
        for layer in layers.iter().rev() {
            let pkg = &layer.package;
            let vars = crate::instanced_static_mesh::construction_variables(&layer.bytes, pkg)
                .map_err(|e| format!("Particle template variables: {e}"))?;
            for (index, row) in pkg.exports.iter().enumerate() {
                if pkg.object(row.class) != Ok("ParticleSystemComponent") {
                    continue;
                }
                let label = vars.get(&((index + 1) as i32)).map_or_else(
                    || row.name.trim_end_matches("_GEN_VARIABLE"),
                    String::as_str,
                );
                if label != name {
                    continue;
                }
                let tags = FPropertyTag::read(&layer.bytes, pkg, row)
                    .map_err(|e| format!("Particle template {name}: {e}"))?;
                let enabled = !tags
                    .iter()
                    .any(|t| t.name == "bAutoActivate" && t.flags & 16 == 0);
                if let Some(t) = tags.iter().find(|t| t.name == "Template") {
                    let id = t
                        .object_index()
                        .map_err(|e| format!("Particle template object: {e}"))?;
                    if id == 0 {
                        return Ok(None);
                    }
                    return pkg
                        .imported_package(id)
                        .map(|v| v.map(|name| (name.to_owned(), enabled)))
                        .map_err(|e| format!("Particle package: {e}"));
                }
            }
        }
        Ok(None)
    }
}

impl FLevelScriptRuntime<'_> {
    /// Update independent instances after all timeline callbacks have finished.
    pub(super) fn update_placed(&mut self, dt: f32) -> Result<(), String> {
        for (&id, (owner, path)) in self.placed {
            if !self.component_alive(*owner, id) {
                self.systems.remove(&id);
                continue;
            }
            let scene = &mut self
                .actors
                .get_mut(owner)
                .ok_or("No particle owner")?
                .data
                .scene;
            let (active, reset) = scene
                .activation
                .get_mut(&id)
                .ok_or("Unregistered particle component")?;
            let active = *active;
            if std::mem::take(reset) {
                self.systems.remove(&id);
            }
            if !active && !self.systems.contains_key(&id) {
                continue;
            }
            let pose = scene
                .world(id)
                .ok_or_else(|| format!("Missing effect component {owner}.{id}"))?;
            let template = self
                .templates
                .get(path)
                .ok_or_else(|| format!("No particle asset {path}"))?
                .as_ref()
                .map_err(|e| format!("Placed system {path}: {e}"))?;
            let instance = self
                .systems
                .entry(id)
                .or_insert_with(|| FPlacedParticleSystem::new(template.clone(), id as u32));
            instance
                .advance(dt, pose, active)
                .map_err(|e| format!("Placed effect {path}: {e}"))?;
            if !active
                && instance
                    .batches
                    .iter()
                    .all(|batch| batch.particles.is_empty())
            {
                self.systems.remove(&id);
            }
        }
        Ok(())
    }

    /// Invoke a particle component method using the handle returned by SpawnEmitterAtLocation.
    pub fn particle_event(
        &mut self,
        serial: u64,
        name: &str,
        args: &mut [Value],
    ) -> Result<Value, String> {
        self.particles
            .invoke(serial, name, args)
            .map_err(|e| format!("Particle event {name}: {e}"))
    }

    /// Locate a spawned emitter until its last particle expires.
    pub fn spawned_sprites(&self, serial: u64) -> Option<&[FSpriteBatch]> {
        self.particles.fx.spawned_sprites(serial)
    }

    /// Iterate the live emitter batches without transferring particle ownership.
    pub fn sprite_batches(&self) -> impl Iterator<Item = &FSpriteBatch> {
        self.systems
            .values()
            .flat_map(|s| s.batches.iter())
            .chain(self.particles.fx.sprite_batches())
    }
}
