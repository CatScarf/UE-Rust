use super::{FLevelScriptBindings, FLevelScriptRuntime};
use crate::particle_system::{FPlacedParticleSystem, FSpriteBatch};
use core_uobject::{frame::FGeneratedClassData, property::FPropertyTag};

impl FLevelScriptBindings {
    /// Resolve a component's Cascade system from the most-derived construction template.
    pub(super) fn particle_template(
        layers: &[FGeneratedClassData],
        name: &str,
    ) -> Result<Option<String>, String> {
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
                if tags
                    .iter()
                    .any(|t| t.name == "bAutoActivate" && t.flags & 16 == 0)
                {
                    return Ok(None);
                }
                if let Some(t) = tags.iter().find(|t| t.name == "Template") {
                    let id = t
                        .object_index()
                        .map_err(|e| format!("Particle template object: {e}"))?;
                    if id == 0 {
                        return Ok(None);
                    }
                    return pkg
                        .imported_package(id)
                        .map(|v| v.map(str::to_owned))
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
            let pose = self
                .actors
                .get(owner)
                .and_then(|a| a.data.scene.world(id))
                .ok_or_else(|| format!("Missing effect component {owner}.{id}"))?;
            let template = self
                .templates
                .get(path)
                .ok_or_else(|| format!("No particle asset {path}"))?;
            let instance = self
                .systems
                .entry(id)
                .or_insert_with(|| FPlacedParticleSystem::new(template.clone(), id as u32));
            instance
                .tick(dt, pose)
                .map_err(|e| format!("Placed effect {path}: {e}"))?;
        }
        Ok(())
    }

    /// Iterate the live emitter batches without transferring particle ownership.
    pub fn sprite_batches(&self) -> impl Iterator<Item = &FSpriteBatch> {
        self.systems.values().flat_map(|s| s.batches.iter())
    }
}
