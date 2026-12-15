use super::{
    FStaticMaterial, FStaticMeshInstance, instance_data::FActorMesh,
    script_material::FScriptMaterialOverrides,
};
use crate::blueprint_generated_class::procedural::FProceduralMeshBindings;
use ue_core::transform::FTransform;

/// Keep all streams indexed identically across a topology replacement.
fn retain<T: Copy>(stream: &mut Vec<T>, faces: &[usize]) {
    if !stream.is_empty() {
        *stream = faces.iter().map(|&i| stream[i]).collect()
    }
}

impl FStaticMeshInstance {
    /// Recover the imported actor when play ends, or replace topology once per successful slice.
    pub(crate) fn publish_procedural(
        &mut self,
        base: FTransform,
        state: &FProceduralMeshBindings,
        materials: &FScriptMaterialOverrides,
        removed: &std::collections::BTreeSet<i32>,
    ) -> Result<(), String> {
        if state.revision == self.procedural_revision {
            return Ok(());
        }
        if state.revision == 0 {
            if let Some(original) = self.original.take() {
                *self = *original
            }
            return Ok(());
        }
        let source = self.original.as_deref().unwrap_or(self);
        let mut result = source
            .rebuild_procedural(base, state, materials, removed)
            .map_err(|e| format!("Rebuild {}: {e}", self.package))?;
        result.procedural_revision = state.revision;
        let mut previous = std::mem::replace(self, result);
        self.original = Some(
            previous
                .original
                .take()
                .unwrap_or_else(|| Box::new(previous)),
        );
        Ok(())
    }

    /// Reuse static triangles and material bindings while replacing procedural sections.
    fn rebuild_procedural(
        &self,
        base: FTransform,
        state: &FProceduralMeshBindings,
        materials: &FScriptMaterialOverrides,
        removed: &std::collections::BTreeSet<i32>,
    ) -> Result<Self, String> {
        let original = self
            .collision
            .as_ref()
            .ok_or("No original collision intervals")?;
        let skip = |id| state.meshes.contains_key(&id) || removed.contains(&id);
        let (mut collision, faces) = original.retained(skip);
        let mut merged = FActorMesh {
            mesh: self
                .procedural_source
                .as_deref()
                .ok_or("Missing initial procedural buffers")?
                .clone(),
            ..Default::default()
        };
        let mesh = &mut merged.mesh;
        retain(&mut mesh.triangles, &faces);
        retain(&mut mesh.normals, &faces);
        retain(&mut mesh.tangents, &faces);
        retain(&mut mesh.uv0, &faces);
        for uv in &mut mesh.extra_uvs {
            retain(uv, &faces)
        }
        retain(&mut mesh.polygon_groups, &faces);
        merged.slots = self.static_materials.clone();
        merged.component_slots = self.component_materials.slots.clone();
        merged.component_slots.retain(|(id, _), _| !skip(*id));
        let mut resources: Vec<_> = (0..merged.slots.len()).map(|i| self.binding(i)).collect();
        let mut colors = faces
            .iter()
            .map(|&i| self.vertex_colors(i))
            .collect::<Vec<_>>();
        for (&id, body) in &state.meshes {
            if removed.contains(&id) {
                continue;
            }
            let proxy = body.mesh.scene_proxy();
            if proxy.mesh.triangles.is_empty() {
                continue;
            }
            let (_, pose) = original
                .component(body.source)
                .ok_or_else(|| format!("No source range {}", body.source))?;
            let response = original
                .responses(body.source)
                .ok_or("No collision response")?;
            collision
                .procedural(
                    merged.mesh.triangles.len(),
                    id,
                    pose,
                    response,
                    body.mesh.use_complex_as_simple,
                    &proxy.spans,
                )
                .map_err(|e| format!("Clipped collision {id}: {e}"))?;
            collision
                .attach_convex(id, pose, &body.hulls)
                .map_err(|e| format!("Slice body {id}: {e}"))?;
            let mut slots = Vec::new();
            for (i, name) in proxy.mesh.materials.iter().enumerate() {
                let binding = materials
                    .get(&(id, i))
                    .map(|v| v.as_ref().clone())
                    .or_else(|| {
                        let slot = body.slots.get(i).copied().flatten()?;
                        self.binding(*self.component_material_slots(body.source, slot).first()?)
                    });
                slots.push(FStaticMaterial {
                    name: name.clone(),
                    imported_name: name.clone(),
                    interface: binding.as_ref().and_then(|v| v.material.clone()),
                });
                resources.push(binding);
            }
            merged
                .append(
                    (id, "ProceduralMesh"),
                    &proxy.mesh,
                    &slots,
                    &[],
                    &[pose],
                    &[],
                )
                .map_err(|e| format!("Append component {id}: {e}"))?;
            colors.extend(proxy.colors);
        }
        let mut result = Self::source(self.package.clone(), &merged.mesh, base)
            .map_err(|e| format!("Clipped geometry: {e}"))?;
        for (slot, resource) in merged.slots.iter_mut().zip(&resources) {
            if let Some(value) = resource {
                slot.interface.clone_from(&value.material)
            }
        }
        result
            .bind_instance_sections(&merged.slots, &[], None, &[], |_, slot, path, _| {
                resources
                    .get(slot.ok_or("Missing material slot")?)
                    .and_then(Option::as_ref)
                    .and_then(|v| v.surface.clone())
                    .ok_or_else(|| format!("Unbound slice material {path}"))?
            })
            .map_err(|e| format!("Clipped materials: {e}"))?;
        collision
            .refit(base)
            .map_err(|e| format!("Clipped body pose: {e}"))?;
        result.collision = Some(Box::new(collision));
        result.vertex_colors = colors;
        result.component_materials.slots = merged.component_slots;
        Ok(result)
    }
}
