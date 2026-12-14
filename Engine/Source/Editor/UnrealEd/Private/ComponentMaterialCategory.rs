use super::{FTransaction, UTransBuffer, UWorld};
use ue_engine::mesh::{EMeshView, FMaterialBinding, FStaticMeshScene};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EMaterialTarget {
    Matching(usize),
    Slot(usize),
    All,
}

/// Count one modified package per actor regardless of the number of slots.
pub(super) fn actors(edits: &[FMaterialEdit]) -> Vec<usize> {
    let mut affected: Vec<_> = edits.iter().map(|e| e.actor).collect();
    affected.dedup();
    affected
}

pub(super) struct FMaterialEdit {
    pub actor: usize,
    package: String,
    slot: usize,
    before: FMaterialBinding,
    after: FMaterialBinding,
}

/// Validate the whole selection before updating any live component.
pub(super) fn apply(
    scene: Option<&mut FStaticMeshScene>,
    edits: &[FMaterialEdit],
    forward: bool,
) -> Result<(), String> {
    let Some(scene) = scene.filter(|s| s.mode == EMeshView::Source) else {
        return Ok(());
    };
    for e in edits {
        let shape = scene
            .components
            .get(e.actor)
            .and_then(Option::as_ref)
            .ok_or_else(|| format!("Actor {} has no source geometry", e.actor))?;
        if shape.package != e.package || e.slot >= shape.static_materials.len() {
            return Err(format!(
                "Material slot {} changed on actor {}",
                e.slot, e.actor
            ));
        }
    }
    for e in edits {
        if let Some(shape) = &mut scene.components[e.actor] {
            shape
                .set_material(e.slot, if forward { &e.after } else { &e.before })
                .map_err(|err| format!("Actor {}: {err}", e.actor))?;
        }
    }
    Ok(())
}

impl UTransBuffer {
    /// Replay live component edits after returning from bounds or collision visualization.
    pub fn restore_materials(&self, scene: &mut FStaticMeshScene) -> Result<(), String> {
        for entry in &self.entries[..self.cursor] {
            if let FTransaction::Materials(edits) = entry {
                apply(Some(scene), edits, true).map_err(|e| format!("Replay materials: {e}"))?;
            }
        }
        Ok(())
    }

    /// Replace matching slots across inspected components as one undoable transaction.
    pub fn set_material(
        &mut self,
        world: &mut UWorld,
        actors: &[usize],
        target: EMaterialTarget,
        replacement: Option<&str>,
        fallback: Option<&str>,
        mut load: impl FnMut(&str) -> Result<ue_engine::material_input::FMaterialResource, String>,
    ) -> Result<(), String> {
        let scene = world
            .geometry
            .as_mut()
            .filter(|s| s.mode == EMeshView::Source)
            .ok_or("No source mesh scene")?;
        let active = *actors.last().ok_or("Empty component selection")?;
        let previous = if let EMaterialTarget::Matching(slot) = target {
            Some(
                scene
                    .components
                    .get(active)
                    .and_then(Option::as_ref)
                    .and_then(|s| s.static_materials.get(slot))
                    .ok_or_else(|| format!("Actor {active} has no slot {slot}"))?
                    .interface
                    .clone(),
            )
        } else {
            None
        };
        let mut edits = Vec::new();
        let mut resources = std::collections::BTreeMap::new();
        for actor in actors
            .iter()
            .copied()
            .collect::<std::collections::BTreeSet<_>>()
        {
            let Some(shape) = scene.components.get(actor).and_then(Option::as_ref) else {
                continue;
            };
            let range = match target {
                EMaterialTarget::Matching(i) | EMaterialTarget::Slot(i) => i..i.saturating_add(1),
                EMaterialTarget::All => 0..shape.static_materials.len(),
            };
            for slot in range {
                let Some(before) = shape.binding(slot) else {
                    continue;
                };
                if previous.as_ref().is_some_and(|p| *p != before.interface)
                    || match replacement {
                        None => !before.overridden,
                        Some(path) => before.interface.as_deref() == Some(path),
                    }
                {
                    continue;
                }
                let interface = replacement.or_else(|| shape.default_material(slot));
                let material = interface.or(fallback);
                let surface = if let Some(path) = material {
                    let result = resources
                        .entry(path.to_owned())
                        .or_insert_with(|| load(path));
                    if replacement.is_some()
                        && let Err(e) = result
                    {
                        return Err(format!("Load replacement {path}: {e}"));
                    }
                    Some(result.clone())
                } else {
                    None
                };
                let after = FMaterialBinding {
                    interface: interface.map(str::to_owned),
                    overridden: replacement.is_some(),
                    material: material.map(str::to_owned),
                    surface,
                };
                edits.push(FMaterialEdit {
                    actor,
                    slot,
                    package: shape.package.clone(),
                    before,
                    after,
                });
            }
        }
        if edits.is_empty() {
            return Ok(());
        }
        apply(Some(scene), &edits, true).map_err(|e| format!("Assign material: {e}"))?;
        for actor in self::actors(&edits) {
            *self.dirty_actors.entry(actor).or_default() += 1;
        }
        self.record(FTransaction::Materials(edits));
        world.modified = true;
        Ok(())
    }
}
