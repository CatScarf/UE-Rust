use ue_core::transform::FTransform;
use ue_engine::scene_component::EComponentMobility;
use ue_engine::{UBookMark, UWorld, local_light::ULocalLightComponent};

type Poses = std::collections::BTreeMap<usize, FTransform>;

type Labels = std::collections::BTreeMap<usize, String>;

#[path = "EditorActorFolders.rs"]
mod folders;

#[derive(Clone, PartialEq)]
enum FLightValue {
    Local(Box<ULocalLightComponent>),
    Directional(f32),
    Sky(f32),
}

#[derive(Clone, PartialEq)]
struct FLightEdit {
    owner: usize,
    value: FLightValue,
}

impl FLightEdit {
    /// Snapshot only the state affected by a scalar edit.
    fn capture(world: &UWorld, owner: usize) -> Option<Self> {
        let p = world.partition.as_ref()?;
        let value = if let Some(light) = p.local_lights.iter().find(|l| l.owner == owner) {
            FLightValue::Local(Box::new(light.clone()))
        } else if let Some(light) = p.lights.iter().find(|l| l.owner == owner) {
            FLightValue::Directional(light.intensity)
        } else {
            FLightValue::Sky(p.sky_lights.iter().find(|l| l.owner == owner)?.intensity)
        };
        Some(Self { owner, value })
    }

    /// Read the scalar corresponding to a Details row.
    fn scalar(&self, property: usize) -> Option<f32> {
        match &self.value {
            FLightValue::Local(light) => light.scalar(property),
            FLightValue::Directional(value) | FLightValue::Sky(value) => {
                (property == 0).then_some(*value)
            }
        }
    }

    /// Preserve coupled local light properties while accepting finite intensity edits.
    fn set_scalar(&mut self, property: usize, value: f32) -> Result<(), String> {
        match &mut self.value {
            FLightValue::Local(light) => light
                .set_scalar(property, value)
                .map_err(|e| format!("Edit local component: {e}")),
            FLightValue::Directional(intensity) | FLightValue::Sky(intensity)
                if property == 0 && value.is_finite() =>
            {
                *intensity = value;
                Ok(())
            }
            _ => Err(format!(
                "Invalid light property {property} or value {value}"
            )),
        }
    }

    /// Exchange with the original component type without overwriting a separately edited transform.
    fn exchange(&mut self, world: &mut UWorld) -> Result<(), String> {
        let owner = self.owner;
        let p = world
            .partition
            .as_mut()
            .ok_or_else(|| format!("Missing partition for light {owner}"))?;
        let missing = || format!("Missing edited light on actor {owner}");
        match &mut self.value {
            FLightValue::Local(light) => std::mem::swap(
                &mut **light,
                p.local_lights
                    .iter_mut()
                    .find(|l| l.owner == owner)
                    .ok_or_else(missing)?,
            ),
            FLightValue::Directional(value) => std::mem::swap(
                value,
                &mut p
                    .lights
                    .iter_mut()
                    .find(|l| l.owner == owner)
                    .ok_or_else(missing)?
                    .intensity,
            ),
            FLightValue::Sky(value) => std::mem::swap(
                value,
                &mut p
                    .sky_lights
                    .iter_mut()
                    .find(|l| l.owner == owner)
                    .ok_or_else(missing)?
                    .intensity,
            ),
        }
        Ok(())
    }
}

#[path = "ComponentMaterialCategory.rs"]
mod materials;
pub use materials::EMaterialTarget;

enum FTransaction {
    Materials(Vec<materials::FMaterialEdit>),
    Components(usize, Vec<ue_engine::scene_component::USceneComponent>),
    Mobility(usize, EComponentMobility),
    Light(FLightEdit),
    EditorVisibility(std::collections::BTreeMap<usize, bool>),
    Folder(folders::FolderEdit),
    Rename(Labels),
    Transform(Poses),
    Bookmark(usize, Option<UBookMark>),
    Bookmarks(Box<[Option<UBookMark>; UBookMark::MAPPED]>),
}

#[derive(Default)]
pub struct UTransBuffer {
    pending: Poses,
    pending_light: Option<FLightEdit>,
    pub dirty_folders: std::collections::BTreeMap<[u32; 4], usize>,
    pub dirty_actors: std::collections::BTreeMap<usize, usize>,
    entries: Vec<FTransaction>,
    cursor: usize,
    map_edits: usize,
}

impl UTransBuffer {
    /// Count the level package once alongside each modified external actor.
    pub fn unsaved_packages(&self) -> usize {
        self.dirty_actors.len() + self.dirty_folders.len() + usize::from(self.map_edits > 0)
    }

    /// Attach a named scene component to the inspected root or detach a user-created child.
    pub fn edit_components(
        &mut self,
        world: &mut UWorld,
        index: usize,
        remove: Option<usize>,
    ) -> Result<(), String> {
        let root = world
            .roots
            .get(&index)
            .ok_or_else(|| format!("Missing root component for {index}"))?;
        let mut children = world
            .instance_components
            .get(&index)
            .cloned()
            .unwrap_or_default();
        if let Some(id) = remove {
            if id >= children.len() {
                return Err(format!("Missing instance component {id}"));
            }
            children.remove(id);
        } else {
            let name = (0..=children.len() + 1)
                .map(|n| {
                    if n == 0 {
                        "Scene".to_owned()
                    } else {
                        format!("Scene{n}")
                    }
                })
                .find(|name| {
                    !root.name.eq_ignore_ascii_case(name)
                        && children.iter().all(|c| !c.name.eq_ignore_ascii_case(name))
                })
                .ok_or("No available scene component name")?;
            children.push(ue_engine::scene_component::USceneComponent {
                name,
                mobility: root.mobility,
            });
        }
        let mut change = FTransaction::Components(index, children);
        Self::exchange(world, &mut change, true)
            .map_err(|e| format!("Update actor components: {e}"))?;
        self.record(change);
        *self.dirty_actors.entry(index).or_default() += 1;
        world.modified = true;
        Ok(())
    }

    /// Record one root mobility edit independent of the active mesh visualization.
    pub fn set_mobility(
        &mut self,
        world: &mut UWorld,
        index: usize,
        value: EComponentMobility,
    ) -> Result<(), String> {
        let root = world
            .roots
            .get_mut(&index)
            .ok_or_else(|| format!("Missing scene component for actor {index}"))?;
        if root.mobility != value {
            let previous = std::mem::replace(&mut root.mobility, value);
            self.record(FTransaction::Mobility(index, previous));
            *self.dirty_actors.entry(index).or_default() += 1;
            world.modified = true;
        }
        Ok(())
    }

    /// Retrieve the gesture origin without copying mesh data.
    pub fn start_pose(&self, i: usize, current: FTransform) -> FTransform {
        self.pending.get(&i).copied().unwrap_or(current)
    }

    /// Save the initial poses only after the entire sample succeeds.
    pub fn transform(&mut self, world: &mut UWorld, mut poses: Poses) -> Result<(), String> {
        Self::swap_poses(world, &mut poses).map_err(|e| format!("Transform selection: {e}"))?;
        for (i, before) in poses {
            if let std::collections::btree_map::Entry::Vacant(slot) = self.pending.entry(i) {
                slot.insert(before);
                *self.dirty_actors.entry(i).or_default() += 1;
            }
        }
        world.modified = true;
        Ok(())
    }

    /// Remove the badge only after the last applied edit for an actor is undone.
    fn release<K: Ord>(counts: &mut std::collections::BTreeMap<K, usize>, i: K) {
        if let std::collections::btree_map::Entry::Occupied(mut entry) = counts.entry(i) {
            if *entry.get() == 1 {
                entry.remove();
            } else {
                *entry.get_mut() -= 1;
            }
        }
    }

    /// Seed numeric entry from the same snapshot used by undo and drag.
    pub fn light_scalar(world: &UWorld, owner: usize, property: usize) -> Option<f32> {
        FLightEdit::capture(world, owner)?.scalar(property)
    }

    /// Sample a drag relative to its start so reversing a cone adjustment restores both angles.
    pub fn edit_light(
        &mut self,
        world: &mut UWorld,
        owner: usize,
        property: usize,
        value: f32,
        dragging: bool,
    ) -> Result<(), String> {
        let target = FLightEdit::capture(world, owner)
            .ok_or_else(|| format!("Missing light on actor {owner}"))?;
        let mut next = self.pending_light.as_ref().unwrap_or(&target).clone();
        if next.owner != owner {
            return Err(format!("Light edit moved from {} to {owner}", next.owner));
        }
        let value = if dragging {
            let start = next
                .scalar(property)
                .ok_or_else(|| format!("Missing drag property {property}"))?;
            if value == 0. {
                next.exchange(world)
                    .map_err(|e| format!("Restore light gesture: {e}"))?;
                return Ok(());
            }
            match property {
                1 => (start + value).clamp(8., 16384.),
                2 | 3 => (start + value).clamp(0., 1000.),
                4 | 5 => (start + value).clamp(1., 80.),
                _ => start + value,
            }
        } else {
            value
        };
        next.set_scalar(property, value)
            .map_err(|e| format!("Set light {owner}: {e}"))?;
        if next != target {
            next.exchange(world)
                .map_err(|e| format!("Update light gesture: {e}"))?;
            if self.pending_light.is_none() {
                self.pending_light = Some(next);
                *self.dirty_actors.entry(owner).or_default() += 1;
            }
            world.modified = true;
        }
        Ok(())
    }

    /// Record one undo entry per gesture without consuming redo for stationary drags.
    pub fn end(&mut self, world: &mut UWorld) {
        if let Some(before) = self.pending_light.take() {
            if FLightEdit::capture(world, before.owner).is_some_and(|after| after == before) {
                Self::release(&mut self.dirty_actors, before.owner);
            } else {
                self.record(FTransaction::Light(before));
            }
            world.modified = self.unsaved_packages() != 0;
        }
        if self.pending.is_empty() {
            return;
        }
        let mut poses = std::mem::take(&mut self.pending);
        poses.retain(|&i, before| {
            let changed = world
                .partition
                .as_ref()
                .and_then(|p| p.transforms.get(i))
                .is_some_and(|after| {
                    before.rotation.0 != after.rotation.0
                        || before.translation != after.translation
                        || before.scale != after.scale
                });
            if !changed {
                Self::release(&mut self.dirty_actors, i);
            }
            changed
        });
        if !poses.is_empty() {
            self.record(FTransaction::Transform(poses));
        }
        world.modified = self.unsaved_packages() != 0;
    }

    /// Record one reversible editor-only visibility edit across the affected rows.
    pub fn set_editor_visibility(
        &mut self,
        world: &mut UWorld,
        actors: Vec<usize>,
        visible: bool,
        extend: bool,
    ) {
        let mut states: std::collections::BTreeMap<_, _> = actors
            .into_iter()
            .filter(|&i| world.editor_visibility(i) == Some(!visible))
            .map(|i| (i, visible))
            .collect();
        if states.is_empty() {
            return;
        }
        self.end(world);
        for (&i, state) in &mut states {
            world.exchange_visibility(i, state);
        }
        if extend
            && self.entries.len() == self.cursor
            && let Some(FTransaction::EditorVisibility(previous)) = self.entries.last_mut()
        {
            previous.append(&mut states);
        } else {
            self.record(FTransaction::EditorVisibility(states));
        }
    }

    /// Save the previous slot only if the bookmark actually changes.
    pub fn bookmark(
        &mut self,
        index: usize,
        slot: &mut Option<UBookMark>,
        next: Option<UBookMark>,
    ) -> bool {
        let pose = |b: UBookMark| (b.location, b.rotation);
        if slot.map(pose) == next.map(pose) {
            return false;
        }
        self.map_edits += 1;
        self.record(FTransaction::Bookmark(index, std::mem::replace(slot, next)));
        true
    }

    /// Change all affected slots in one undo step while preserving bookmark order.
    pub fn manage_bookmarks(&mut self, world: &mut UWorld, compact: bool) {
        let mut next = [None; UBookMark::MAPPED];
        if compact {
            for (dest, mark) in next.iter_mut().zip(world.bookmarks.iter().flatten()) {
                *dest = Some(*mark);
            }
        }
        if world
            .bookmarks
            .iter()
            .zip(&next)
            .all(|(a, b)| a.is_some() == b.is_some())
        {
            return;
        }
        let saved = std::mem::replace(&mut world.bookmarks, next);
        self.map_edits += 1;
        self.record(FTransaction::Bookmarks(Box::new(saved)));
        world.modified = true;
    }

    /// Update all selected display labels without renaming their external packages.
    pub fn rename(
        &mut self,
        world: &mut UWorld,
        targets: &[usize],
        text: &str,
    ) -> Result<(), String> {
        let label = ue_engine::actor_editor_utils::validate_actor_label(text)
            .map_err(|e| format!("Invalid actor label: {e}"))?;
        let mut labels = Labels::new();
        for &i in targets {
            let actor = world
                .actors
                .get(i)
                .ok_or_else(|| format!("Missing rename target {i}"))?;
            if actor.label != label {
                labels.insert(i, label.to_owned());
            }
        }
        if labels.is_empty() {
            return Ok(());
        }
        self.end(world);
        Self::swap_labels(world, &mut labels).map_err(|e| format!("Rename selection: {e}"))?;
        for &i in labels.keys() {
            *self.dirty_actors.entry(i).or_default() += 1;
        }
        self.record(FTransaction::Rename(labels));
        world.modified = true;
        Ok(())
    }

    /// Check every descriptor before exchanging labels with the undo buffer.
    fn swap_labels(world: &mut UWorld, labels: &mut Labels) -> Result<(), String> {
        let p = world
            .partition
            .as_mut()
            .ok_or("Actor labels require a loaded partition")?;
        if let Some(i) = labels
            .keys()
            .find(|&&i| i >= world.actors.len() || i >= p.actors.len())
        {
            return Err(format!("Actor {i} is no longer in the partition"));
        }
        for (&i, label) in labels {
            std::mem::swap(&mut world.actors[i].label, label);
            p.actors[i].label.clone_from(&world.actors[i].label);
        }
        Ok(())
    }

    /// Discard the redo branch once the user has made a new edit.
    fn record(&mut self, change: FTransaction) {
        self.entries.truncate(self.cursor);
        self.entries.push(change);
        self.cursor += 1;
    }

    /// Exchange the stored state with the live state before advancing the history cursor.
    pub fn apply(&mut self, world: &mut UWorld, redo: bool) -> Result<(), String> {
        self.end(world);
        let index = if redo {
            self.cursor
        } else if self.cursor > 0 {
            self.cursor - 1
        } else {
            return Ok(());
        };
        let Some(change) = self.entries.get_mut(index) else {
            return Ok(());
        };
        Self::exchange(world, change, redo)
            .map_err(|e| format!("Apply transaction {index}: {e}"))?;
        let affected = match change {
            FTransaction::Materials(edits) => Some(materials::actors(edits)),
            FTransaction::Components(i, _) | FTransaction::Mobility(i, _) => Some(vec![*i]),
            FTransaction::Light(light) => Some(vec![light.owner]),
            FTransaction::EditorVisibility(_) => Some(Vec::new()),
            FTransaction::Folder(edit) => {
                if redo {
                    *self.dirty_folders.entry(edit.guid).or_default() += 1;
                } else {
                    Self::release(&mut self.dirty_folders, edit.guid);
                }
                Some(edit.actors.keys().copied().collect())
            }
            FTransaction::Transform(poses) => Some(poses.keys().copied().collect::<Vec<_>>()),
            FTransaction::Rename(labels) => Some(labels.keys().copied().collect()),
            _ => None,
        };
        if let Some(actors) = affected {
            for i in actors {
                if redo {
                    *self.dirty_actors.entry(i).or_default() += 1;
                } else {
                    Self::release(&mut self.dirty_actors, i);
                }
            }
        } else if redo {
            self.map_edits += 1;
        } else {
            self.map_edits -= 1;
        }
        self.cursor = index + usize::from(redo);
        world.modified = self.unsaved_packages() != 0;
        Ok(())
    }

    /// Restore an in-progress transform without truncating the redo branch.
    pub fn cancel(&mut self, world: &mut UWorld) -> Result<(), String> {
        if let Some(before) = &mut self.pending_light {
            before
                .exchange(world)
                .map_err(|e| format!("Cancel light drag: {e}"))?;
            Self::release(&mut self.dirty_actors, before.owner);
            self.pending_light = None;
            world.modified = self.unsaved_packages() != 0;
        }
        if !self.pending.is_empty() {
            Self::swap_poses(world, &mut self.pending).map_err(|e| format!("Cancel drag: {e}"))?;
            for &i in self.pending.keys() {
                Self::release(&mut self.dirty_actors, i);
            }
            self.pending.clear();
            world.modified = self.unsaved_packages() != 0;
        }
        Ok(())
    }

    /// Swap the saved state with its live counterpart, including derived bounds.
    fn exchange(world: &mut UWorld, change: &mut FTransaction, redo: bool) -> Result<(), String> {
        match change {
            FTransaction::Materials(edits) => {
                materials::apply(world.geometry.as_mut(), edits, redo)
                    .map_err(|e| format!("Restore component materials: {e}"))?
            }
            FTransaction::Components(i, saved) => {
                if !world.roots.contains_key(i) {
                    return Err(format!("Restore components: missing root {i}"));
                }
                let previous = world.instance_components.remove(i).unwrap_or_default();
                if !saved.is_empty() {
                    world.instance_components.insert(*i, std::mem::take(saved));
                }
                *saved = previous;
            }
            FTransaction::Mobility(i, saved) => {
                let root = world
                    .roots
                    .get_mut(i)
                    .ok_or_else(|| format!("Restore mobility: missing root for actor {i}"))?;
                std::mem::swap(&mut root.mobility, saved);
            }
            FTransaction::Light(saved) => {
                saved
                    .exchange(world)
                    .map_err(|e| format!("Restore light: {e}"))?;
            }
            FTransaction::EditorVisibility(states) => {
                for (&i, state) in states {
                    world.exchange_visibility(i, state);
                }
            }
            FTransaction::Folder(edit) => edit
                .exchange(world)
                .map_err(|e| format!("Restore folder: {e}"))?,
            FTransaction::Rename(labels) => Self::swap_labels(world, labels)
                .map_err(|e| format!("Restore actor labels: {e}"))?,
            FTransaction::Bookmarks(saved) => std::mem::swap(saved.as_mut(), &mut world.bookmarks),
            FTransaction::Bookmark(i, saved) => {
                let slot = world
                    .bookmarks
                    .get_mut(*i)
                    .ok_or_else(|| format!("Missing bookmark {i}"))?;
                std::mem::swap(saved, slot);
            }
            FTransaction::Transform(poses) => {
                Self::swap_poses(world, poses).map_err(|e| format!("Restore selection: {e}"))?
            }
        }
        Ok(())
    }

    /// Reverse earlier swaps if a later instance rejects the requested pose.
    fn swap_poses(world: &mut UWorld, poses: &mut Poses) -> Result<(), String> {
        for (i, saved) in poses.iter_mut() {
            if let Err(error) = Self::swap_actor(world, *i, saved) {
                let failed = *i;
                for (&j, previous) in poses.range_mut(..failed).rev() {
                    Self::swap_actor(world, j, previous)
                        .map_err(|e| format!("Actor {failed}: {error}, rollback {j}: {e}"))?;
                }
                return Err(format!("Actor {failed}: {error}"));
            }
        }
        Ok(())
    }

    /// Refresh derived bounds before exchanging one actor pose.
    fn swap_actor(world: &mut UWorld, i: usize, saved: &mut FTransform) -> Result<(), String> {
        if saved
            .translation
            .iter()
            .chain(&saved.scale)
            .chain(&saved.rotation.0)
            .any(|v| !(*v as f32).is_finite())
        {
            return Err(format!("Unrepresentable render transform on actor {i}"));
        }
        if saved.scale.iter().any(|s| s.abs() < 1e-8) {
            return Err(format!("Non-invertible scale on actor {i}"));
        }

        let partition = world
            .partition
            .as_mut()
            .ok_or("No active map for transform")?;
        let visualization = partition.has_editor_primitive(i);
        let pose = partition
            .transforms
            .get_mut(i)
            .ok_or_else(|| format!("Missing actor {i}"))?;
        let actor = world
            .actors
            .get_mut(i)
            .ok_or_else(|| format!("Missing actor bounds {i}"))?;
        if let Some(scene) = &mut world.geometry
            && (!visualization || scene.components.get(i).is_some_and(Option::is_some))
        {
            let instance = scene
                .components
                .get_mut(i)
                .and_then(Option::as_mut)
                .ok_or_else(|| format!("Missing geometry {i}"))?;
            instance
                .transform(*pose, *saved)
                .map_err(|e| format!("Restore actor {i}: {e}"))?;
            actor.location = instance.center;
            actor.size = instance.size;
        } else {
            let desc = &partition.actors[i];
            let bounds = if partition.runtime_bounds {
                &desc.runtime
            } else {
                &desc.editor
            };
            let (center, size) = bounds
                .as_ref()
                .map_or((saved.translation, [0.; 3]), |b| b.world_box(*saved));
            actor.location = center.map(|x| x as f32);
            actor.size = size.map(|x| x as f32);
        }
        if let Some(level) = &mut partition.persistent_level {
            for proxy in level.camera_proxies.iter_mut().filter(|p| p.owner == i) {
                let old = pose.child(proxy.relative, [false; 3]);
                let next = saved.child(proxy.relative, [false; 3]);
                proxy
                    .mesh
                    .transform(old, next)
                    .map_err(|e| format!("Move camera proxy {i}: {e}"))?;
            }
        }
        if let Some(light) = partition.lights.iter_mut().find(|light| light.owner == i) {
            light.direction = saved
                .rotation
                .rotate([-1., 0., 0.])
                .map(|value| value as f32);
        }
        std::mem::swap(saved, pose);
        Ok(())
    }
}
