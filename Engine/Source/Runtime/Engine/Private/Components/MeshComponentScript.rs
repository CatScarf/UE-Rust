use super::FMaterialBinding;
use super::FStaticMeshInstance;
use crate::material_input::FMaterialGraph;
use std::{collections::BTreeMap, sync::Arc};
use ue_core::paths::FContentMounts;

#[derive(Default)]
pub(crate) struct FScriptMaterials {
    mounts: FContentMounts,
    loaded: BTreeMap<String, Arc<FMaterialBinding>>,
}

impl FScriptMaterials {
    /// Share one material graph per imported package over the lifetime of this play session.
    pub(crate) fn open(content: &std::path::Path) -> Result<Self, String> {
        Ok(Self {
            mounts: FContentMounts::read(content)
                .map_err(|e| format!("Script content roots: {e}"))?,
            loaded: Default::default(),
        })
    }

    /// Compile an interface through the regular static mesh material translator.
    pub(crate) fn resolve(&mut self, path: &str) -> Result<Arc<FMaterialBinding>, String> {
        if let Some(binding) = self.loaded.get(path) {
            return Ok(binding.clone());
        }
        let file = self
            .mounts
            .resolve(path)
            .map_err(|e| format!("Material {path}: {e}"))?
            .ok_or_else(|| format!("Missing material {path}"))?;
        let graph =
            FMaterialGraph::load_instance(&file, &[], Some(path), |name| self.mounts.resolve(name))
                .map_err(|e| format!("Load material {path}: {e}"))?;
        let surface = graph
            .surface
            .map_err(|e| format!("Compile material {path}: {e}"))?;
        let value = Arc::new(FMaterialBinding {
            interface: Some(path.into()),
            material: Some(path.into()),
            overridden: true,
            surface: Some(Ok(surface)),
        });
        self.loaded.insert(path.into(), value.clone());
        Ok(value)
    }
}

#[derive(Default)]
pub(super) struct FComponentMaterialState {
    pub slots: BTreeMap<(i32, usize), Vec<usize>>,
    saved: BTreeMap<usize, (FMaterialBinding, Option<i32>)>,
}

pub(crate) type FScriptMaterialOverrides = BTreeMap<(i32, usize), Arc<FMaterialBinding>>;

impl FStaticMeshInstance {
    /// Recover the actor-wide slot indices assigned to a component during mesh merging.
    pub fn component_material_slots(&self, component: i32, slot: usize) -> &[usize] {
        self.component_materials
            .slots
            .get(&(component, slot))
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    /// Restore the initial dynamic instance identity alongside the surface after EndPlay.
    fn restore_material(&mut self, index: usize) -> Result<(), String> {
        let (original, dynamic) = self
            .component_materials
            .saved
            .get(&index)
            .ok_or("Missing original material")?
            .clone();
        self.set_material(index, &original)
            .map_err(|e| format!("Restore slot {index}: {e}"))?;
        for section in self
            .sections
            .iter_mut()
            .filter(|s| s.material_index == Some(index))
        {
            section.dynamic_material = dynamic;
        }
        self.component_materials.saved.remove(&index);
        Ok(())
    }

    /// Apply a component override to all polygon groups and preserve untouched slots.
    pub(crate) fn publish_materials(
        &mut self,
        values: &FScriptMaterialOverrides,
    ) -> Result<(), String> {
        if values.is_empty() && self.component_materials.saved.is_empty() {
            return Ok(());
        }
        let mut resolved = BTreeMap::new();
        for (&(component, slot), binding) in values {
            let indices = self.component_material_slots(component, slot);
            if indices.is_empty() {
                return Err(format!("No material slot {slot} on component {component}"));
            }
            for &index in indices {
                resolved.insert(index, binding);
            }
        }
        let reset: Vec<_> = self
            .component_materials
            .saved
            .keys()
            .filter(|index| !resolved.contains_key(*index))
            .copied()
            .collect();
        for index in reset {
            self.restore_material(index)
                .map_err(|e| format!("Revert scripted material: {e}"))?;
        }
        for (index, binding) in resolved {
            if self.component_materials.saved.contains_key(&index)
                && self
                    .static_materials
                    .get(index)
                    .is_some_and(|s| s.interface == binding.interface)
            {
                continue;
            }
            let original = self
                .binding(index)
                .ok_or_else(|| format!("Invalid script slot {index}"))?;
            let dynamic = self
                .sections
                .iter()
                .find(|s| s.material_index == Some(index))
                .and_then(|s| s.dynamic_material);
            self.component_materials
                .saved
                .entry(index)
                .or_insert((original, dynamic));
            self.set_material(index, binding)
                .map_err(|e| format!("Apply script slot {index}: {e}"))?;
        }
        Ok(())
    }
}
