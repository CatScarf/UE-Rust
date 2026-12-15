use core_uobject::frame::Value;
use procedural_mesh_component::{
    EProcMeshSliceCapOption, UKismetProceduralMeshLibrary, UProceduralMeshComponent,
};
use std::{collections::BTreeMap, sync::Arc};
use ue_core::transform::{FTransform, FVector};

#[derive(Clone)]
pub(crate) struct FScriptMesh {
    pub mesh: Arc<UProceduralMeshComponent>,
    pub source: i32,
    pub slots: Vec<Option<usize>>,
    pub detached: Option<FTransform>,
    velocity: Option<FVector>,
}

#[derive(Clone, Default)]
pub(crate) struct FProceduralMeshBindings {
    pub meshes: BTreeMap<i32, FScriptMesh>,
    pub revision: u64,
}

impl FProceduralMeshBindings {
    /// Share the serialized buffers with the initial state until the first topology change.
    pub(super) fn bind(&mut self, id: i32, source: &UProceduralMeshComponent) {
        self.meshes.insert(
            id,
            FScriptMesh {
                mesh: Arc::new(source.clone()),
                source: id,
                slots: (0..source.sections().len()).map(Some).collect(),
                detached: None,
                velocity: None,
            },
        );
    }

    /// Advance detached rigid bodies under uniform world acceleration.
    pub(super) fn advance(&mut self, dt: f32, gravity: f64) {
        let time = f64::from(dt);
        for body in self.meshes.values_mut() {
            if let (Some(pose), Some(velocity)) = (&mut body.detached, &mut body.velocity) {
                for (axis, speed) in pose.translation.iter_mut().zip(&*velocity) {
                    *axis += speed * time
                }
                pose.translation[2] += 0.5 * gravity * time * time;
                velocity[2] += gravity * time;
            }
        }
    }

    /// Toggle dynamic motion for a newly detached component.
    pub(super) fn simulate(&mut self, id: i32, enabled: bool) -> Result<(), String> {
        let body = self.meshes.get_mut(&id).ok_or("Unknown procedural body")?;
        if body.detached.is_none() {
            return Err("Cannot simulate an attached procedural mesh".into());
        }
        if enabled {
            body.velocity.get_or_insert([0.; 3]);
        } else {
            body.velocity = None
        }
        Ok(())
    }
}

impl super::FLevelScriptRuntime<'_> {
    /// Inspect procedural geometry owned by a linked level actor.
    pub fn procedural_mesh(&self, id: i32) -> Option<&UProceduralMeshComponent> {
        self.actors
            .values()
            .filter(|actor| !actor.destroyed && !actor.removed.contains(&id))
            .find_map(|actor| {
                actor
                    .data
                    .scene
                    .procedural
                    .meshes
                    .get(&id)
                    .map(|v| v.mesh.as_ref())
            })
    }

    /// Enumerate the transient mesh handles generated from one authored component.
    pub fn procedural_halves(&self, source: i32) -> Vec<i32> {
        self.actors
            .values()
            .filter(|actor| !actor.destroyed)
            .flat_map(|actor| {
                actor
                    .data
                    .scene
                    .procedural
                    .meshes
                    .iter()
                    .filter_map(move |(&id, v)| {
                        (v.source == source && v.detached.is_some() && !actor.removed.contains(&id))
                            .then_some(id)
                    })
            })
            .collect()
    }
}

impl super::actor_script::FActorReceiver<'_, '_> {
    /// Resolve a material reference in either the active class package or the placed level.
    pub(super) fn script_interface(
        &mut self,
        value: &Value,
    ) -> Result<Option<Arc<crate::mesh::FMaterialBinding>>, String> {
        let path = match value {
            Value::Object(0) => return Ok(None),
            Value::Object(index) => self
                .active_package()
                .ok_or("Missing class package")?
                .imported_package(*index)
                .map_err(|e| format!("Material import {index}: {e}"))?
                .ok_or("No material package")?
                .to_owned(),
            Value::ExternalObject(path, _) => path.clone(),
            _ => return Err(format!("Invalid script material {value:?}")),
        };
        self.script_materials
            .resolve(&path)
            .map(Some)
            .map_err(|e| format!("Material {path}: {e}"))
    }

    /// Dispatch the native Kismet cut and write its returned component into the persistent frame.
    pub(super) fn slice_mesh(&mut self, args: &mut [Value]) -> Result<Value, String> {
        let [
            Value::Object(id),
            Value::Vector(point),
            Value::Vector(normal),
            Value::Bool(create),
            out,
            Value::Int(mode),
            material,
        ] = args
        else {
            return Err(format!("Invalid slice arguments {args:?}"));
        };
        let option = match *mode {
            0 => EProcMeshSliceCapOption::NoCap,
            1 => EProcMeshSliceCapOption::CreateNewSectionForCap,
            2 => EProcMeshSliceCapOption::UseLastSectionForCap,
            _ => return Err(format!("Invalid cap option {mode}")),
        };
        let cap = if *mode == 1 {
            self.script_interface(material)
                .map_err(|e| format!("Cap material: {e}"))?
        } else {
            None
        };
        let scene = &mut self
            .actors
            .get_mut(&self.id)
            .ok_or("Missing slice actor")?
            .data
            .scene;
        let pose = scene
            .world(*id)
            .ok_or_else(|| format!("Missing slice transform {id}"))?;
        let bindings = &mut scene.procedural;
        let body = bindings
            .meshes
            .get_mut(id)
            .ok_or_else(|| format!("No procedural component {id}"))?;
        let result = UKismetProceduralMeshLibrary::slice_procedural_mesh(
            Arc::make_mut(&mut body.mesh),
            pose,
            *point,
            *normal,
            *create,
            option,
        )
        .map_err(|e| format!("Component {id} clipping: {e}"))?;
        bindings.revision += 1;
        if let Some(index) = result.cap_section
            && *mode == 1
        {
            body.slots.resize(index + 1, None);
            if let Some(binding) = &cap {
                scene.materials.insert((*id, index), binding.clone());
            }
        }
        *out = Value::Object(0);
        if let Some(mesh) = result.other_half {
            let handle = *self.next_component;
            *self.next_component = handle
                .checked_sub(1)
                .filter(|v| *v > 0)
                .ok_or("No procedural handles")?;
            let mut slots = Vec::new();
            for (slot, original) in result.other_material_indices.into_iter().enumerate() {
                slots.push(original.and_then(|i| body.slots.get(i).copied().flatten()));
                let material = match original {
                    Some(i) => scene.materials.get(&(*id, i)),
                    None => cap.as_ref(),
                };
                if let Some(value) = material.cloned() {
                    scene.materials.insert((handle, slot), value);
                }
            }
            let source = body.source;
            bindings.meshes.insert(
                handle,
                FScriptMesh {
                    mesh: Arc::new(mesh),
                    source,
                    slots,
                    detached: Some(pose),
                    velocity: None,
                },
            );
            *out = Value::Object(handle);
        }
        Ok(Value::Void)
    }
}
