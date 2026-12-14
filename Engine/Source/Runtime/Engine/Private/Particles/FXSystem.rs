use super::{FMeshParticle, UParticleSystem, instances::UParticleSystemComponent};
use crate::blueprint_generated_class::FParticleSystemSpawn;
use std::{collections::BTreeMap, sync::Arc};

#[derive(Default)]
pub struct FFXSystem {
    active: Vec<UParticleSystemComponent>,
    frame: Vec<FMeshParticle>,
}

impl FFXSystem {
    /// Warm referenced systems during level binding to avoid disk access at impact.
    pub(crate) fn preload(
        content: &std::path::Path,
        classes: &BTreeMap<i32, Vec<core_uobject::frame::FGeneratedClassData>>,
    ) -> Result<super::FParticleTemplates, String> {
        let mut templates = BTreeMap::new();
        for class in classes.values().flatten() {
            for (i, item) in class.package.imports.iter().enumerate() {
                if item.class_name != "ParticleSystem" {
                    continue;
                }
                let index = i32::try_from(i + 1).map_err(|e| format!("Particle import: {e}"))?;
                let Some(path) = class
                    .package
                    .imported_package(-index)
                    .map_err(|e| format!("Emitter asset {}: {e}", item.name))?
                else {
                    continue;
                };
                if !path.starts_with("/Game/") || templates.contains_key(path) {
                    continue;
                }
                let template = UParticleSystem::load(content, path)
                    .map(Arc::new)
                    .map_err(|e| format!("Particle system for {}: {e}", class.package_name));
                if let Err(reason) = &template {
                    tracing::warn!(%path,%reason,"Particle import unavailable for activation")
                }
                templates.insert(path.to_owned(), template);
            }
        }
        Ok(templates)
    }
    /// Simulate existing components before emitting new bursts at age zero.
    pub fn tick(
        &mut self,
        dt: f32,
        requests: &[FParticleSystemSpawn],
        templates: &super::FParticleTemplates,
    ) -> Result<(), String> {
        if dt < 0. || !dt.is_finite() {
            return Err(format!("Invalid particle delta {dt}"));
        }
        self.frame.clear();
        for component in &mut self.active {
            component
                .tick(dt, &mut self.frame)
                .map_err(|e| format!("Particle tick: {e}"))?
        }
        self.active.retain(|component| !component.expired());
        for request in requests {
            let template = templates
                .get(&request.system)
                .ok_or_else(|| format!("No loaded particle system {}", request.system))?
                .as_ref()
                .map_err(|e| format!("Activate {}: {e}", request.system))?;
            let mut component = UParticleSystemComponent::new(template.clone(), request.clone());
            component
                .tick(0., &mut self.frame)
                .map_err(|e| format!("Activate {}: {e}", request.system))?;
            if !component.expired() {
                self.active.push(component)
            }
        }
        Ok(())
    }
    /// Resolve a live or dormant component without exposing the implementation to the VM.
    pub(crate) fn emitting(&self, serial: u64) -> Option<bool> {
        self.active
            .iter()
            .find(|c| c.serial() == serial)
            .map(UParticleSystemComponent::emitting)
    }

    /// Change spawning without invalidating the handle returned by gameplay statics.
    pub(crate) fn activate(
        &mut self,
        serial: u64,
        enabled: bool,
        reset: bool,
    ) -> Result<(), String> {
        let instance = self
            .active
            .iter_mut()
            .find(|c| c.serial() == serial)
            .ok_or("Expired effect component")?;
        instance.activate(enabled, reset);
        Ok(())
    }

    /// Bind spatial methods directly to the pose consumed by the next simulation.
    pub(crate) fn transform(&mut self, serial: u64) -> Option<&mut ue_core::transform::FTransform> {
        self.active
            .iter_mut()
            .find(|c| c.serial() == serial)
            .map(UParticleSystemComponent::transform)
    }

    /// Unregister component render contributions before releasing its handle.
    pub(crate) fn destroy(&mut self, serial: u64) {
        self.active.retain(|c| c.serial() != serial);
        self.frame.retain(|sample| sample.system != serial);
    }

    /// Expose active sprite emitters alongside the independent mesh stream.
    pub(crate) fn sprite_batches(&self) -> impl Iterator<Item = &super::FSpriteBatch> {
        self.active.iter().flat_map(|component| component.batches())
    }
    /// Resolve a component handle without relying on unstable storage indices.
    pub(crate) fn spawned_sprites(&self, serial: u64) -> Option<&[super::FSpriteBatch]> {
        self.active
            .iter()
            .find(|c| c.serial() == serial)
            .map(UParticleSystemComponent::batches)
    }
    /// Report live samples without resimulating when another view draws the scene.
    pub fn particles(&self) -> &[FMeshParticle] {
        &self.frame
    }
    /// Discard instance state and transient scene contributions at EndPlay.
    pub fn reset(&mut self) {
        self.frame.clear();
        self.active.clear();
    }
}
