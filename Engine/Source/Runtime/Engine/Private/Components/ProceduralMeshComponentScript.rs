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
    gravity_enabled: bool,
    mass_override: Option<f64>,
    previous: Option<FTransform>,
    pub hulls: Arc<Vec<crate::convex::FKConvexElem>>,
}

#[derive(Clone, Default)]
pub(crate) struct FProceduralMeshBindings {
    pub meshes: BTreeMap<i32, FScriptMesh>,
    pub revision: u64,
}

impl FProceduralMeshBindings {
    /// Share the serialized buffers with the initial state until the first topology change.
    pub(super) fn bind(
        &mut self,
        id: i32,
        source: &UProceduralMeshComponent,
        hulls: Arc<Vec<crate::convex::FKConvexElem>>,
    ) {
        self.meshes.insert(
            id,
            FScriptMesh {
                mesh: Arc::new(source.clone()),
                source: id,
                slots: (0..source.sections().len()).map(Some).collect(),
                detached: None,
                hulls,
                previous: None,
                gravity_enabled: true,
                mass_override: None,
                velocity: None,
            },
        );
    }

    /// Advance detached rigid bodies under uniform world acceleration.
    pub(super) fn advance(&mut self, dt: f32, gravity: f64) {
        let time = f64::from(dt);
        for body in self.meshes.values_mut() {
            if let (Some(pose), Some(velocity)) = (&mut body.detached, &mut body.velocity) {
                body.previous = Some(*pose);
                for (axis, speed) in pose.translation.iter_mut().zip(&*velocity) {
                    *axis += speed * time
                }
                if !body.gravity_enabled {
                    continue;
                }
                pose.translation[2] += 0.5 * gravity * time * time;
                velocity[2] += gravity * time;
            }
        }
    }

    /// Sweep detached hulls over the just-integrated frame and remove closing normal velocity.
    pub(super) fn solve(&mut self, world: &crate::UWorld, owner: usize) -> Result<(), String> {
        for (&id, body) in &mut self.meshes {
            let (Some(previous), Some(pose), Some(velocity)) =
                (body.previous.take(), &mut body.detached, &mut body.velocity)
            else {
                continue;
            };
            let mut delta: FVector =
                std::array::from_fn(|i| pose.translation[i] - previous.translation[i]);
            pose.translation = previous.translation;
            for _ in 0..3 {
                let mut distance = delta[0].hypot(delta[1]).hypot(delta[2]);
                if distance <= 1e-10 {
                    break;
                }
                let dir = delta.map(|x| x / distance);
                let mut best = None;
                for hull in body.hulls.iter() {
                    let points = hull
                        .vertices
                        .iter()
                        .map(|&v| pose.position(v))
                        .collect::<Vec<_>>();
                    let query = chaos::FConvexSweep::new(&points, &hull.indices, dir)
                        .map_err(|e| format!("Component {id} sweep: {e}"))?;
                    if let Some(hit) = world.sweep_convex(owner, &query, dir, distance)
                        && best.is_none_or(|old| hit.precedes(old, dir))
                    {
                        distance = hit.distance;
                        best = Some(hit)
                    }
                }
                for i in 0..3 {
                    pose.translation[i] += dir[i] * distance;
                    delta[i] -= dir[i] * distance;
                }
                let Some(hit) = best else { break };
                for vector in [&mut *velocity, &mut delta] {
                    let inward = vector
                        .iter()
                        .zip(hit.normal)
                        .map(|(v, n)| v * n)
                        .sum::<f64>()
                        .min(0.);
                    for (v, n) in vector.iter_mut().zip(hit.normal) {
                        *v -= inward * n
                    }
                }
            }
        }
        Ok(())
    }

    /// Route rigid body commands only when this component owns procedural geometry.
    pub(super) fn physics(
        &mut self,
        id: i32,
        pose: FTransform,
        name: &str,
        args: &[Value],
    ) -> Result<Option<Value>, String> {
        let Some(body) = self.meshes.get_mut(&id) else {
            return Ok(None);
        };
        match (name, args) {
            ("SetSimulatePhysics", [Value::Bool(enabled)]) => self
                .simulate(id, *enabled)
                .map_err(|e| format!("Simulation: {e}"))?,
            ("SetEnableGravity", [Value::Bool(enabled)]) => body.gravity_enabled = *enabled,
            ("IsGravityEnabled", []) => return Ok(Some(Value::Bool(body.gravity_enabled))),
            ("IsSimulatingPhysics", [] | [Value::Name(_)]) => {
                return Ok(Some(Value::Bool(body.velocity.is_some())));
            }
            ("GetMass", []) => {
                return Ok(Some(Value::Float(
                    body.mass(pose)
                        .map_err(|e| format!("Calculate mass: {e}"))? as f32,
                )));
            }
            ("GetCenterOfMass", [] | [Value::Name(_)]) => {
                let (_, center) = body
                    .properties(pose)
                    .map_err(|e| format!("Center of mass: {e}"))?;
                return Ok(Some(Value::Vector(center)));
            }
            ("SetMassOverrideInKg", [Value::Name(_), Value::Float(kg), Value::Bool(enabled)])
                if kg.is_finite() =>
            {
                body.mass_override = enabled.then_some(f64::from(*kg).max(0.001))
            }
            ("GetPhysicsLinearVelocity", [] | [Value::Name(_)]) => {
                return Ok(Some(Value::Vector(body.velocity.unwrap_or_default())));
            }
            (
                "SetPhysicsLinearVelocity",
                [Value::Vector(speed), Value::Bool(add), Value::Name(_)],
            ) => body
                .set_velocity(*speed, *add)
                .map_err(|e| format!("Linear velocity: {e}"))?,
            ("AddImpulse", [Value::Vector(impulse), Value::Name(_), Value::Bool(change)]) => {
                let mass = if *change {
                    1.
                } else {
                    body.mass(pose).map_err(|e| format!("Impulse mass: {e}"))?
                };
                body.set_velocity(impulse.map(|v| v / mass), true)
                    .map_err(|e| format!("Impulse: {e}"))?
            }
            _ => return Ok(None),
        }
        Ok(Some(Value::Void))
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

impl FScriptMesh {
    /// Combine simple shapes in component space before applying the instance scale.
    fn properties(&self, pose: FTransform) -> Result<(f64, FVector), String> {
        let mut moment = [0.; 3];
        let mut volume = 0.;
        for (index, hull) in self.hulls.iter().enumerate() {
            let (weight, center) = hull
                .volume_and_center()
                .map_err(|e| format!("Mass shape {index}: {e}"))?;
            for i in 0..3 {
                moment[i] += weight * center[i]
            }
            volume += weight;
        }
        if volume <= 0. {
            return Err("No simple collision volume".into());
        }
        let scaled = volume * pose.scale.iter().product::<f64>().abs();
        Ok((scaled, pose.position(moment.map(|v| v / volume))))
    }

    /// Apply the default physical material density in kg per cubic centimeter and mass exponent.
    fn mass(&self, pose: FTransform) -> Result<f64, String> {
        if let Some(kg) = self.mass_override {
            return Ok(kg);
        }
        let (volume, _) = self
            .properties(pose)
            .map_err(|e| format!("Body volume: {e}"))?;
        Ok((volume * 0.001).powf(0.75).max(0.001))
    }

    /// Apply a linear velocity change to an active dynamic body.
    fn set_velocity(&mut self, value: FVector, add: bool) -> Result<(), String> {
        if let Some(speed) = &mut self.velocity {
            let next = if add {
                std::array::from_fn(|i| speed[i] + value[i])
            } else {
                value
            };
            if !next.iter().all(|v| v.is_finite()) {
                return Err("Invalid body speed".into());
            }
            *speed = next;
        }
        Ok(())
    }
}

impl super::FLevelScriptRuntime<'_> {
    /// Send a physics call to a live component using the Blueprint native binding.
    pub fn procedural_physics(
        &mut self,
        id: i32,
        name: &str,
        args: &[Value],
    ) -> Result<Value, String> {
        let pose = self
            .component_transform(id)
            .ok_or_else(|| format!("Missing component pose {id}"))?;
        let actor = self
            .actors
            .values_mut()
            .find(|a| {
                !a.destroyed
                    && !a.removed.contains(&id)
                    && a.data.scene.procedural.meshes.contains_key(&id)
            })
            .ok_or("No procedural owner")?;
        actor
            .data
            .scene
            .procedural
            .physics(id, pose, name, args)
            .map_err(|e| format!("Procedural {name}: {e}"))?
            .ok_or_else(|| format!("Invalid physics call {name}"))
    }

    /// Access the component's current simple shapes after construction or clipping.
    pub fn procedural_hulls(&self, id: i32) -> Option<&[crate::convex::FKConvexElem]> {
        self.actors
            .values()
            .filter(|a| !a.destroyed && !a.removed.contains(&id))
            .find_map(|a| {
                a.data
                    .scene
                    .procedural
                    .meshes
                    .get(&id)
                    .map(|m| m.hulls.as_slice())
            })
    }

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
            Value::Object(index) if *index > 0 => self
                .materials
                .get(index)
                .or_else(|| self.runtime_materials.get(index))
                .cloned()
                .ok_or_else(|| format!("Unbound dynamic material {index}"))?,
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
        let plane = crate::convex::FCutPlane::new(pose, *point, *normal)
            .map_err(|e| format!("Collision slice pose: {e}"))?;
        let [kept_hulls, detached_hulls] = plane
            .split(&body.hulls, *create)
            .map_err(|e| format!("Cut collision: {e}"))?;
        let result = UKismetProceduralMeshLibrary::slice_procedural_mesh(
            Arc::make_mut(&mut body.mesh),
            pose,
            *point,
            *normal,
            *create,
            option,
        )
        .map_err(|e| format!("Component {id} clipping: {e}"))?;
        body.hulls = Arc::new(kept_hulls);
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
                    hulls: Arc::new(detached_hulls),
                    previous: None,
                    gravity_enabled: true,
                    mass_override: None,
                    velocity: None,
                },
            );
            *out = Value::Object(handle);
        }
        Ok(Value::Void)
    }
}
