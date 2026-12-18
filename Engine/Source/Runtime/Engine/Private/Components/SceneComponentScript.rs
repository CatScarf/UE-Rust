use crate::pawn::controller::FHitResult;
use core_uobject::frame::Value;
use std::collections::BTreeMap;
use ue_core::transform::{FQuat, FTransform};

#[derive(Clone)]
pub(super) struct FSceneComponentBindings {
    pub slot: usize,
    pub(super) procedural: super::procedural::FProceduralMeshBindings,
    pub(super) materials: crate::mesh::script_material::FScriptMaterialOverrides,
    attached_lights: BTreeMap<usize, (i32, FTransform)>,
    labels: BTreeMap<i32, String>,
    text: BTreeMap<String, String>,
    pub(super) parent: FTransform,
    base: FTransform,

    pub(super) splines: super::spline_script::FSplineBindings,
    parents: BTreeMap<i32, i32>,
    initial: BTreeMap<i32, FTransform>,
    effects: BTreeMap<i32, (FTransform, FTransform)>,
    pub(super) activation: BTreeMap<i32, (bool, bool)>,
    overrides: BTreeMap<i32, FTransform>,
}

impl FSceneComponentBindings {
    /// Index the placed, non-instanced mesh components owned by this actor.
    pub(super) fn gather(
        partition: &crate::partition::UWorldPartition,
        slot: usize,
    ) -> Result<Self, String> {
        let parent = *partition
            .transforms
            .get(slot)
            .ok_or("Missing component owner transform")?;
        let mut initial = BTreeMap::new();
        if let Some(root) = partition
            .persistent_level
            .as_ref()
            .and_then(|level| level.meshes.get(&slot))
            && root.export > 0
        {
            initial.insert(root.export, FTransform::identity());
        }
        let mut procedural = super::procedural::FProceduralMeshBindings::default();
        let mut splines = super::spline_script::FSplineBindings::default();
        if let Some(components) = partition
            .persistent_level
            .as_ref()
            .and_then(|level| level.attached.get(&slot))
        {
            for item in components {
                if !item.instanced
                    && let [pose] = item.instances.as_slice()
                {
                    initial.insert(item.export, *pose);
                    if let Some(mesh) = &item.procedural {
                        procedural.bind(item.export, mesh, item.hulls.clone())
                    }
                    if let Some(params) = &item.spline {
                        splines.bind_mesh(item.export, params)
                    }
                }
            }
        }
        Ok(Self {
            slot,
            materials: Default::default(),
            attached_lights: Default::default(),
            labels: Default::default(),
            text: Default::default(),
            parent,
            base: parent,
            parents: Default::default(),
            initial,
            effects: Default::default(),
            activation: Default::default(),
            procedural,
            splines,
            overrides: BTreeMap::new(),
        })
    }
    /// Keep non-mesh transform channels outside the mesh collision interval map.
    pub(super) fn bind_effect(&mut self, id: i32, pose: FTransform) {
        self.effects.insert(id, (pose, pose));
    }

    /// Record a root or attached component export on external World Partition actors.
    pub(super) fn bind_external(
        &mut self,
        bytes: &[u8],
        package: &core_uobject::package::FPackage,
        actor_id: i32,
        root: i32,
    ) -> Result<(), String> {
        self.initial.insert(root, FTransform::identity());
        for (idx, exp) in package.exports.iter().enumerate() {
            let cid = (idx + 1) as i32;
            if exp.outer != actor_id {
                continue;
            }
            let kind = package.object(exp.class).unwrap_or("");
            if matches!(kind, "StaticMeshComponent" | "SceneComponent") {
                let fields = core_uobject::property::FPropertyTag::read(bytes, package, exp)
                    .map_err(|e| format!("External component {}: {e}", exp.name))?;
                let (rel, _) = crate::level::ULevel::transform(&fields)
                    .map_err(|e| format!("External transform {}: {e}", exp.name))?;
                self.initial.entry(cid).or_insert(rel);
                if kind == "SceneComponent" && cid != root {
                    self.effects.entry(cid).or_insert((rel, rel));
                }
            }
        }
        Ok(())
    }
    /// Preserve the map component identity independently from the Blueprint field name.
    pub(super) fn bind_text(&mut self, id: i32, name: &str) {
        self.labels.insert(id, name.into());
    }
    /// Share the text setter between script calls and native gameplay code.
    pub(super) fn set_text(&mut self, id: i32, value: &str) -> Result<(), String> {
        let label = self
            .labels
            .get(&id)
            .ok_or_else(|| format!("Missing text component {id}"))?;
        if self.text.get(label).map(String::as_str) != Some(value) {
            self.text.insert(label.clone(), value.to_owned());
        }
        Ok(())
    }

    /// Keep the light offset in the parent mesh frame for scripted movement.
    pub(super) fn bind_light(&mut self, slot: usize, parent: i32, pose: FTransform) {
        let local = self.world(parent).map_or(pose, |anchor| {
            self.base.child(pose, [false; 3]).relative_to(anchor)
        });
        self.attached_lights.insert(slot, (parent, local));
    }

    /// Compose the local light pose after all component writes for the frame.
    pub(super) fn update_lights(
        &self,
        lights: &mut [crate::local_light::ULocalLightComponent],
    ) -> Result<(), String> {
        for (&index, &(parent, local)) in &self.attached_lights {
            if self.parent != self.base || !self.overrides.is_empty() {
                let pose = self.world(parent).unwrap_or(self.parent);
                let light = lights
                    .get_mut(index)
                    .ok_or_else(|| format!("Unbound light {index}"))?;
                light.relative = pose.child(local, [false; 3]).relative_to(self.base);
            }
        }
        Ok(())
    }

    /// Read local transform fields used by Blueprint component contexts.
    pub(super) fn property(&self, id: i32, name: &str) -> Option<Value> {
        let pose = self.overrides.get(&id).or_else(|| self.initial.get(&id))?;
        match name {
            "RelativeLocation" => Some(Value::Vector(pose.translation)),
            "RelativeRotation" => Some(Value::Rotator(pose.rotation.rotator())),
            "RelativeScale3D" => Some(Value::Vector(pose.scale)),
            _ => None,
        }
    }
    /// Apply a complete actor pose after validating the sweep mode and spatial values.
    pub(super) fn set_transform(
        &mut self,
        pose: FTransform,
        sweep: &Value,
        hit: &mut Value,
    ) -> Result<(), String> {
        Self::unswept(sweep, hit).map_err(|e| format!("Set root pose: {e}"))?;
        if !pose
            .translation
            .iter()
            .chain(&pose.scale)
            .chain(&pose.rotation.0)
            .all(|x| x.is_finite())
        {
            return Err("Nonfinite root pose".into());
        }
        self.parent = pose;
        Ok(())
    }

    /// Compose an unswept root rotation in actor space.
    pub(super) fn rotate(
        &mut self,
        delta: [f64; 3],
        sweep: &Value,
        hit: &mut Value,
    ) -> Result<(), String> {
        Self::unswept(sweep, hit).map_err(|e| format!("Rotate root: {e}"))?;
        if delta != [0.; 3] {
            self.parent.rotation = self
                .parent
                .child(
                    FTransform {
                        rotation: FQuat::from_rotator(delta),
                        ..FTransform::identity()
                    },
                    [false; 3],
                )
                .rotation;
        }
        Ok(())
    }

    /// Preserve the immediate mesh parent when the level stores flattened transforms.
    pub(super) fn bind_hierarchy(
        &mut self,
        bytes: &[u8],
        package: &core_uobject::package::FPackage,
        root: i32,
    ) -> Result<(), String> {
        let mut relative = BTreeMap::new();
        for (&id, &pose) in &self.initial {
            if id == root {
                continue;
            }
            let item = crate::level::ULevel::export(package, id)
                .map_err(|e| format!("Attachment {id}: {e}"))?;
            let tags = core_uobject::property::FPropertyTag::read(bytes, package, item)
                .map_err(|e| format!("Attachment tags {id}: {e}"))?;
            let parent = crate::level::ULevel::reference(&tags, "AttachParent")
                .map_err(|e| format!("Parent of {id}: {e}"))?;
            if parent > 0
                && parent != root
                && !self.initial.contains_key(&parent)
                && package.exports.get(parent as usize - 1).is_some_and(|e| {
                    e.outer == item.outer && package.object(e.class) == Ok("SceneComponent")
                })
            {
                let owner = crate::level::ULevel::export(package, parent)
                    .map_err(|e| format!("Pivot export: {e}"))?;
                let fields = core_uobject::property::FPropertyTag::read(bytes, package, owner)
                    .map_err(|e| format!("Pivot data: {e}"))?;
                let pivot = crate::instanced_static_mesh::FLevelMeshComponent::attachment(
                    bytes,
                    package,
                    owner,
                    root,
                    self.parent,
                    &fields,
                )
                .map_err(|e| format!("Pivot pose: {e}"))?;
                self.effects.insert(parent, (pivot, pivot));
                self.parents.insert(id, parent);
                relative.insert(id, pose.relative_to(pivot));
            }
            if parent != root
                && let Some(&base) = self.initial.get(&parent)
            {
                self.parents.insert(id, parent);
                relative.insert(id, pose.relative_to(base));
            }
        }
        self.initial.extend(relative);
        Ok(())
    }

    /// Resolve nested local poses against the current parent rather than the saved world pose.
    fn attachment(&self, id: i32) -> FTransform {
        self.parents
            .get(&id)
            .and_then(|p| self.world(*p))
            .unwrap_or(self.parent)
    }

    /// Reproject from original geometry so root motion does not accumulate vertex drift.
    fn render_poses(&self) -> std::borrow::Cow<'_, BTreeMap<i32, FTransform>> {
        if self.parent == self.base
            && (self.parents.is_empty()
                || (self.overrides.is_empty() && self.effects.values().all(|(a, b)| a == b)))
        {
            return std::borrow::Cow::Borrowed(&self.overrides);
        }
        let mut poses = BTreeMap::new();
        for &id in self.initial.keys() {
            if self.parent == self.base
                && !self.parents.contains_key(&id)
                && !self.overrides.contains_key(&id)
            {
                continue;
            }
            if let Some(world) = self.world(id) {
                poses.insert(id, world.relative_to(self.base));
            }
        }
        std::borrow::Cow::Owned(poses)
    }

    /// Return the world-space rotation of the owning actor.
    pub(super) fn rotation(&self) -> [f64; 3] {
        self.parent.rotation.rotator()
    }

    /// Read the current world pose before any subsequent timeline callbacks.
    pub(super) fn world(&self, id: i32) -> Option<FTransform> {
        if let Some(pose) = self.procedural.meshes.get(&id).and_then(|m| m.detached) {
            return Some(pose);
        }
        self.overrides
            .get(&id)
            .or_else(|| self.initial.get(&id))
            .or_else(|| self.effects.get(&id).map(|v| &v.1))
            .map(|pose| self.attachment(id).child(*pose, [false; 3]))
    }
    /// Return scripted transforms to the original component poses on EndPlay.
    pub(super) fn reset(&mut self) {
        self.parent = self.base;

        self.overrides.clear();
        self.materials.clear();
        self.splines.reset();
        for (initial, current) in self.effects.values_mut() {
            *current = *initial
        }
        self.text.clear();
    }
    /// Send one combined pose per actor to the renderer and physics scene.
    pub(super) fn publish(&self, scene: &mut crate::mesh::FStaticMeshScene) -> Result<(), String> {
        self.publish_actor(scene, &Default::default())
            .map_err(|e| format!("Sequence pose: {e}"))
    }
    /// Publish live actor components after removing those destroyed by the script.
    pub(super) fn publish_actor(
        &self,
        scene: &mut crate::mesh::FStaticMeshScene,
        removed: &std::collections::BTreeSet<i32>,
    ) -> Result<(), String> {
        if self.initial.is_empty() && self.labels.is_empty() && self.materials.is_empty() {
            return Ok(());
        }
        if let Some(mesh) = scene.components.get_mut(self.slot).and_then(Option::as_mut) {
            mesh.publish_procedural(self.base, &self.procedural, &self.materials, removed)
                .map_err(|e| format!("Procedural actor {}: {e}", self.slot))?;
            mesh.publish_materials(&self.materials)
                .map_err(|e| format!("Scene materials {}: {e}", self.slot))?;
            if !self.labels.is_empty() {
                mesh.update_text(self.parent, &self.text)
                    .map_err(|e| format!("Actor {} labels: {e}", self.slot))?;
            }
            let mut poses = self.render_poses();
            if !self.procedural.meshes.is_empty()
                || !removed.is_empty()
                || poses.keys().any(|id| mesh.component_faces(*id).is_none())
            {
                let current = poses.to_mut();
                current
                    .retain(|id, _| !removed.contains(id) && mesh.component_faces(*id).is_some());
                for (&id, body) in &self.procedural.meshes {
                    if let Some(pose) = body.detached
                        && mesh.component_faces(id).is_some()
                    {
                        current.insert(id, pose.relative_to(self.base));
                    }
                }
            }
            mesh.update_components(self.base, &poses, &self.splines.published)
                .map_err(|e| format!("Actor {} geometry: {e}", self.slot))?
        } else if !self.overrides.is_empty() || !self.text.is_empty() {
            return Err(format!(
                "Missing actor mesh {} for {:?}",
                self.slot, self.text
            ));
        }
        Ok(())
    }
    /// Resolve component functions in the owning actor's scene hierarchy.
    pub(super) fn invoke(
        &mut self,
        id: i32,
        name: &str,
        args: &mut [Value],
    ) -> Option<Result<Value, String>> {
        if let Some(result) = self.splines.invoke(id, name, args) {
            return Some(result);
        }
        if self.labels.contains_key(&id) {
            return Some(match (name, &*args) {
                ("K2_SetText" | "SetText", [Value::String(value)]) => self
                    .set_text(id, value)
                    .map(|()| Value::Void)
                    .map_err(|e| format!("Set component text: {e}")),
                _ => Err(format!("Unsupported text method {name} {args:?}")),
            });
        }
        if let Some(state) = self.activation.get_mut(&id) {
            match (name, &*args) {
                ("SetActive", [Value::Bool(active), Value::Bool(reset)]) => {
                    state.0 = *active;
                    state.1 |= *active && *reset;
                    return Some(Ok(Value::Void));
                }
                ("Activate", [Value::Bool(reset)]) => {
                    state.0 = true;
                    state.1 |= *reset;
                    return Some(Ok(Value::Void));
                }
                ("Deactivate", []) => {
                    state.0 = false;
                    return Some(Ok(Value::Void));
                }
                ("IsActive", []) => return Some(Ok(Value::Bool(state.0))),
                _ => {}
            }
        }
        if let Some(&(_, pose)) = self.effects.get(&id) {
            return Some(self.call(id, pose, name, args));
        }
        let initial = *self.initial.get(&id)?;
        let pose = self.overrides.get(&id).copied().unwrap_or(initial);
        Some(self.call(id, pose, name, args))
    }
    /// Match unswept scene component setters and return the reflected empty hit.
    fn unswept(sweep: &Value, hit: &mut Value) -> Result<(), String> {
        if !matches!(sweep, Value::Bool(false)) {
            return Err("Component move requires a blocking sweep".into());
        }
        *hit = Value::Struct("HitResult".into(), FHitResult::pins(None));
        Ok(())
    }
    /// Evaluate spatial pins and keep relative writes visible inside the current VM frame.
    fn call(
        &mut self,
        id: i32,
        mut pose: FTransform,
        name: &str,
        args: &mut [Value],
    ) -> Result<Value, String> {
        let parent = self.attachment(id);
        let result = Self::spatial(parent, &mut pose, name, args)
            .map_err(|e| format!("Component {id}: {e}"))?;
        if matches!(result, Value::Void) {
            if let Some(value) = self.effects.get_mut(&id) {
                value.1 = pose;
            } else {
                self.overrides.insert(id, pose);
            }
        }
        Ok(result)
    }

    /// Share unswept transform operations between actor-owned and transient components.
    pub(super) fn spatial(
        parent: FTransform,
        transform: &mut FTransform,
        name: &str,
        args: &mut [Value],
    ) -> Result<Value, String> {
        use Value::{Bool, Rotator, Transform, Vector};
        let mut pose = *transform;
        let world = parent.child(pose, [false; 3]);
        match (name, args) {
            ("GetUpVector", []) => return Ok(Vector(world.rotation.rotate([0., 0., 1.]))),
            ("GetForwardVector", []) => return Ok(Vector(world.rotation.rotate([1., 0., 0.]))),
            ("K2_GetComponentLocation", []) => return Ok(Vector(world.translation)),
            ("K2_GetComponentScale", []) => return Ok(Vector(world.scale)),
            ("K2_GetComponentToWorld" | "GetComponentTransform", []) => {
                return Ok(Transform(Box::new(world)));
            }
            ("GetRelativeTransform", []) => return Ok(Transform(Box::new(pose))),
            ("K2_GetComponentRotation", []) => return Ok(Rotator(world.rotation.rotator())),
            ("GetRelativeRotation", []) => return Ok(Rotator(pose.rotation.rotator())),
            (
                "K2_AddLocalRotation" | "K2_AddRelativeRotation" | "K2_AddWorldRotation",
                [Rotator(r), sweep, hit] | [Rotator(r), sweep, hit, Bool(_)],
            ) => {
                Self::unswept(sweep, hit).map_err(|e| format!("Rotate: {e}"))?;
                let delta = FTransform {
                    rotation: FQuat::from_rotator(*r),
                    ..FTransform::identity()
                };
                pose.rotation = match name {
                    "K2_AddLocalRotation" => pose.child(delta, [false; 3]).rotation,
                    "K2_AddWorldRotation" => {
                        delta.child(world, [false; 3]).relative_to(parent).rotation
                    }
                    _ => delta.child(pose, [false; 3]).rotation,
                };
            }
            ("GetRelativeLocation", []) => return Ok(Vector(pose.translation)),
            ("GetRelativeScale3D", []) => return Ok(Vector(pose.scale)),
            ("SetRelativeScale3D", [Vector(s)]) => pose.scale = *s,
            ("SetWorldScale3D", [Vector(s)]) => {
                pose.scale = FTransform { scale: *s, ..world }.relative_to(parent).scale
            }
            (
                "K2_SetRelativeLocation" | "K2_SetWorldLocation",
                [Vector(v), sweep, hit] | [Vector(v), sweep, hit, Bool(_)],
            ) => {
                Self::unswept(sweep, hit).map_err(|e| format!("Location: {e}"))?;
                pose.translation = if name == "K2_SetWorldLocation" {
                    parent.inverse_position(*v)
                } else {
                    *v
                };
            }
            (
                "K2_AddRelativeLocation" | "K2_AddWorldOffset" | "K2_AddLocalOffset",
                [Vector(v), sweep, hit] | [Vector(v), sweep, hit, Bool(_)],
            ) => {
                Self::unswept(sweep, hit).map_err(|e| format!("Offset: {e}"))?;
                let delta = match name {
                    "K2_AddLocalOffset" => pose.rotation.rotate(*v),
                    _ => *v,
                };
                pose.translation = if name == "K2_AddWorldOffset" {
                    parent.inverse_position(std::array::from_fn(|i| world.translation[i] + v[i]))
                } else {
                    std::array::from_fn(|i| pose.translation[i] + delta[i])
                };
            }
            (
                "K2_SetRelativeRotation" | "K2_SetWorldRotation",
                [Rotator(r), sweep, hit] | [Rotator(r), sweep, hit, Bool(_)],
            ) => {
                Self::unswept(sweep, hit).map_err(|e| format!("Rotation: {e}"))?;
                let rotation = FQuat::from_rotator(*r);
                pose.rotation = if name == "K2_SetWorldRotation" {
                    FTransform { rotation, ..world }
                        .relative_to(parent)
                        .rotation
                } else {
                    rotation
                };
            }
            (
                "K2_SetRelativeTransform" | "K2_SetWorldTransform",
                [Transform(t), sweep, hit, Bool(_)],
            ) => {
                Self::unswept(sweep, hit).map_err(|e| format!("Transform: {e}"))?;
                pose = if name == "K2_SetWorldTransform" {
                    t.relative_to(parent)
                } else {
                    **t
                };
            }
            _ => return Err(format!("Unsupported component method {name}")),
        }
        if !pose
            .translation
            .iter()
            .chain(&pose.scale)
            .chain(&pose.rotation.0)
            .all(|v| v.is_finite())
        {
            return Err(format!("Invalid component pose from {name}"));
        }
        *transform = pose;
        Ok(Value::Void)
    }
}
