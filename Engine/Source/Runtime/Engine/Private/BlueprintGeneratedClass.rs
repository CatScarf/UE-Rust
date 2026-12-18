use crate::{
    game_mode_base::FGameClass, level::ULevel, local_light::ULocalLightComponent,
    timeline::FTimeline,
};
use core_uobject::{
    frame::{FGeneratedClassData, FPersistentUberGraphFrame, FScriptClass, Value},
    package::FPackage,
    property::FPropertyTag,
};
use std::{collections::BTreeMap, path::Path};

#[path = "ActorInput.rs"]
mod actor_input;
#[path = "Components/PrimitiveComponentInput.rs"]
mod pointer;
#[path = "LevelSequencePlayer.rs"]
mod sequence;
pub use actor_input::FScreenMessage;
#[path = "ActorScript.rs"]
mod actor_script;
#[path = "CharacterScript.rs"]
mod character_script;
#[path = "ActorLifecycle.rs"]
mod lifecycle;
#[path = "Components/PrimitiveComponentOverlap.rs"]
mod overlaps;
#[path = "Components/BoxComponent.rs"]
mod trigger;
pub use trigger::UBoxComponent;
#[path = "Components/ShapeComponent.rs"]
mod shape;
pub use shape::FOverlapShape;
#[path = "ActorTick.rs"]
mod actor_tick;
#[path = "Particles/ParticleSystemComponent.rs"]
mod particles;
#[path = "Particles/ParticleSystemComponentBinding.rs"]
mod placed;
#[path = "Components/ProceduralMeshComponentScript.rs"]
pub(crate) mod procedural;
#[path = "Components/SceneComponentScript.rs"]
mod scene;
#[path = "Components/SplineComponentScript.rs"]
mod spline_script;
pub use particles::{FNiagaraAttachment, FParticleSystemSpawn};
#[path = "Collision/WorldCollisionScript.rs"]
mod trace;
use crate::sphere_component::USphereComponent;
pub use trace::{FScriptInteraction, FScriptTraceHit};

#[derive(Default)]
pub struct FLevelScriptBindings {
    actor_classes: Vec<(i32, String)>,
    gravity_z: f64,
    sequences: BTreeMap<i32, sequence::FLevelSequencePlayer>,
    pointer: pointer::FPointerBindings,
    placed: BTreeMap<i32, (i32, String)>,
    shapes: Vec<FOverlapShape>,
    templates: crate::particle_system::FParticleTemplates,
    content: std::path::PathBuf,
    profiles: Option<crate::collision_profile::UCollisionProfile>,
    classes: BTreeMap<i32, Vec<FGeneratedClassData>>,
    actors: BTreeMap<i32, FActorBinding>,
    spheres: BTreeMap<i32, USphereComponent>,
    lights: BTreeMap<i32, usize>,
    materials: BTreeMap<i32, String>,
}

#[derive(Clone)]
struct FActorBinding {
    character: Option<Box<character_script::FPlacedCharacter>>,
    tick: actor_tick::FActorTickFunction,
    input: actor_input::FActorInputBinding,
    scene: scene::FSceneComponentBindings,
    interfaces: Vec<String>,
    tags: Vec<String>,
    class: i32,
    delegates: BTreeMap<String, Vec<crate::timeline::FScriptDelegate>>,
    fields: BTreeMap<String, Value>,
    timelines: BTreeMap<i32, FTimeline>,
}

struct FScriptActor {
    destroyed: bool,
    flushing: bool,
    callbacks: Vec<(crate::timeline::FScriptDelegate, Vec<Value>)>,
    removed: std::collections::BTreeSet<i32>,
    latent: crate::latent::FLatentActionManager,
    begun: bool,
    data: FActorBinding,
    frames: Vec<FPersistentUberGraphFrame>,
}

pub struct FLevelScriptRuntime<'a> {
    actor_classes: &'a [(i32, String)],
    pub input_content: &'a std::path::Path,
    gravity_z: f64,
    sequences: BTreeMap<i32, sequence::FLevelSequencePlayer>,
    sequence_defaults: &'a BTreeMap<i32, sequence::FLevelSequencePlayer>,
    pointer: &'a pointer::FPointerBindings,
    placed: &'a BTreeMap<i32, (i32, String)>,
    systems: BTreeMap<i32, crate::particle_system::FPlacedParticleSystem>,
    frame: u64,
    random: u32,
    overlaps: overlaps::FComponentOverlaps,
    delta_seconds: f32,
    next_component: i32,
    shapes: &'a [FOverlapShape],
    touching: std::collections::BTreeSet<(i32, u64)>,
    ticks: Vec<i32>,
    input: actor_input::FActorInputStack,
    view_mode: Option<crate::EViewModeIndex>,
    templates: &'a crate::particle_system::FParticleTemplates,
    sources: &'a BTreeMap<i32, Vec<FGeneratedClassData>>,
    particles: particles::FParticleSystemSpawns,
    script_materials: crate::mesh::script_material::FScriptMaterials,
    profiles: Option<&'a crate::collision_profile::UCollisionProfile>,
    classes: BTreeMap<i32, Vec<FScriptClass<'a>>>,
    initial_actors: &'a BTreeMap<i32, FActorBinding>,
    actors: BTreeMap<i32, FScriptActor>,
    spheres: &'a BTreeMap<i32, USphereComponent>,
    lights: &'a BTreeMap<i32, usize>,
    components: &'a mut [ULocalLightComponent],
    materials: &'a BTreeMap<i32, String>,
    parameters: BTreeMap<i32, BTreeMap<String, Value>>,
    render_targets: BTreeMap<i32, crate::texture_render_target_2d::UTextureRenderTarget2D>,
    rt_assets: BTreeMap<String, i32>,
    canvases: BTreeMap<i32, (i32, crate::canvas_render_target_2d::UCanvas)>,
    runtime_materials: BTreeMap<i32, String>,
    runtime_programs: BTreeMap<String, crate::material_compiler::FMaterialProgram>,
    mesh_overrides: BTreeMap<(i32, i32), String>,
    streaming_levels: Vec<crate::level_streaming::ULevelStreaming>,
    data_layer_manager: Option<crate::data_layer_manager::UDataLayerManager>,
}

impl FLevelScriptBindings {
    /// Resolve an imported generated class once per map, independently of actor instance state.
    fn class(
        &mut self,
        content: &Path,
        map: &FPackage,
        index: i32,
    ) -> Result<&[FGeneratedClassData], String> {
        if let std::collections::btree_map::Entry::Vacant(slot) = self.classes.entry(index) {
            let name = map.object(index).map_err(|e| format!("Class name: {e}"))?;
            let package_name = map
                .imported_package(index)
                .map_err(|e| format!("Class package {name}: {e}"))?
                .ok_or("Null actor class")?
                .to_owned();
            let class = FGameClass {
                name: name.into(),
                package: package_name.clone(),
            };
            let layers = class
                .hierarchy(content)
                .map_err(|e| format!("Class hierarchy {name}: {e}"))?;
            if layers.is_empty() {
                return Err(format!("No generated layers for {name}"));
            }
            slot.insert(layers);
        }
        self.classes
            .get(&index)
            .map(Vec::as_slice)
            .ok_or_else(|| format!("Missing linked class {index}"))
    }

    /// Gather actors with interactive shapes or automatically activated timeline components.
    pub fn for_interaction(
        content: &Path,
        bytes: &[u8],
        partition: &crate::partition::UWorldPartition,
    ) -> Result<Self, String> {
        let map = FPackage::read(bytes).map_err(|e| format!("Interaction map: {e}"))?;
        let level = partition
            .persistent_level
            .as_ref()
            .ok_or("No persistent level")?;
        let owners: std::collections::BTreeSet<_> = map
            .exports
            .iter()
            .filter_map(|e| match map.object(e.class) {
                Ok("SphereComponent") => Some(Ok(e.outer)),
                Ok("BoxComponent" | "CapsuleComponent") => Some(
                    FPropertyTag::read(bytes, &map, e)
                        .map(|tags| {
                            if tags.iter().any(|tag| {
                                matches!(
                                    tag.name.as_str(),
                                    "OnComponentBeginOverlap" | "OnComponentEndOverlap"
                                )
                            }) {
                                e.outer
                            } else {
                                0
                            }
                        })
                        .map_err(|err| format!("Overlap bindings {}: {err}", e.name)),
                ),
                Ok("TimelineComponent") => Some(Ok(e.outer)),
                _ => None,
            })
            .collect::<Result<_, String>>()
            .map_err(|e| format!("Interactive actors: {e}"))?;
        let mut roots = Vec::new();
        let mut linked = Self::default();
        linked
            .pointer
            .gather(content, bytes, &map, partition, &mut roots)
            .map_err(|e| format!("Pointer delegates: {e}"))?;
        let mut scripted_owners = std::collections::BTreeSet::new();
        for component in &map.exports {
            match map.object(component.class) {
                Ok("TextRenderComponent" | "ProceduralMeshComponent") => {
                    scripted_owners.insert(component.outer);
                }
                Ok("MaterialInstanceDynamic") if component.outer > 0 => {
                    let parent = ULevel::export(&map, component.outer)
                        .map_err(|e| format!("Material outer: {e}"))?;
                    scripted_owners.insert(
                        if map.object(parent.class) == Ok("StaticMeshComponent") {
                            parent.outer
                        } else {
                            component.outer
                        },
                    );
                }
                _ => {}
            }
        }
        let mut lifecycle = BTreeMap::new();
        for &id in &level.actor_exports {
            if !owners.contains(&id) && !scripted_owners.contains(&id) {
                continue;
            }
            let export = ULevel::export(&map, id).map_err(|e| format!("Trace actor: {e}"))?;
            let kind = map
                .object(export.class)
                .map_err(|e| format!("Trace class: {e}"))?;
            if export.class < 0 && kind.ends_with("_C") {
                if !owners.contains(&id) {
                    let active = match lifecycle.entry(export.class) {
                        std::collections::btree_map::Entry::Occupied(e) => *e.get(),
                        std::collections::btree_map::Entry::Vacant(e) => {
                            let layers = linked
                                .class(content, &map, export.class)
                                .map_err(|e| format!("Read lifecycle of {kind}: {e}"))?;
                            let active = Self::has_lifecycle(layers);
                            if !active {
                                linked.classes.remove(&export.class);
                            }
                            *e.insert(active)
                        }
                    };
                    if !active {
                        continue;
                    }
                }
                roots.push(id)
            }
        }
        linked
            .link_roots(content, bytes, partition, map, roots)
            .map_err(|e| format!("Interaction bindings: {e}"))
    }

    /// Bind a selected level actor and the other placed actors referenced by its object fields.
    pub fn link(
        content: &Path,
        bytes: &[u8],
        partition: &crate::partition::UWorldPartition,
        root: i32,
    ) -> Result<Self, String> {
        Self::link_many(content, bytes, partition, &[root])
    }

    /// Bind an explicit set of level actors regardless of shape or BeginPlay markers.
    pub fn link_many(
        content: &Path,
        bytes: &[u8],
        partition: &crate::partition::UWorldPartition,
        roots: &[i32],
    ) -> Result<Self, String> {
        let map = FPackage::read(bytes).map_err(|e| format!("Level package: {e}"))?;
        Self::default()
            .link_roots(content, bytes, partition, map, roots.to_vec())
            .map_err(|e| format!("Link actors: {e}"))
    }

    /// Link external World Partition actors identified by partition slot indices.
    pub fn for_external_actors(
        content: &Path,
        assets: &[asset_registry::FAssetData],
        partition: &crate::partition::UWorldPartition,
        slots: &[usize],
    ) -> Result<Self, String> {
        let mut linked = Self {
            content: content.to_owned(),
            profiles: Some(
                crate::collision_profile::UCollisionProfile::load(Some(content))
                    .map_err(|e| format!("External collision: {e}"))?,
            ),
            ..Self::default()
        };
        for &slot in slots {
            linked.bind_external_slot(content, assets, partition, slot)?;
        }
        Ok(linked)
    }

    /// Load and bind one external World Partition actor package at the given partition slot.
    fn bind_external_slot(
        &mut self,
        content: &Path,
        assets: &[asset_registry::FAssetData],
        partition: &crate::partition::UWorldPartition,
        slot: usize,
    ) -> Result<(), String> {
        let &asset_idx = partition
            .source
            .get(slot)
            .ok_or_else(|| format!("Missing external source slot {slot}"))?;
        let asset = assets
            .get(asset_idx)
            .ok_or_else(|| format!("Invalid asset index {asset_idx}"))?;
        let bytes = std::fs::read(&asset.path)
            .map_err(|e| format!("Read external actor {}: {e}", asset.package_name))?;
        let pkg = FPackage::read(&bytes)
            .map_err(|e| format!("Parse external actor {}: {e}", asset.package_name))?;
        let (actor_idx, actor) = pkg
            .exports
            .iter()
            .enumerate()
            .find(|(_, e)| {
                e.class < 0
                    && pkg
                        .object(e.class)
                        .is_ok_and(|c| c.ends_with("_C") && !c.starts_with("Default__"))
            })
            .ok_or_else(|| format!("Missing Blueprint actor export in {}", asset.package_name))?;
        let export_id = (actor_idx + 1) as i32;
        let class_name = pkg.object(actor.class).unwrap_or("");
        let class_pkg = pkg
            .imported_package(actor.class)?
            .ok_or("Missing external actor class package")?;
        let layers = FGameClass {
            name: class_name.into(),
            package: class_pkg.into(),
        }
        .hierarchy(content)?;
        let actor_id = (100_000 + slot) as i32;
        let class_key = -actor_id;
        let fields = Self::defaults(&layers, false)?;
        let mut scene_bind = scene::FSceneComponentBindings::gather(partition, slot)?;
        let tags = FPropertyTag::read(&bytes, &pkg, actor)?;
        let root = ULevel::reference(&tags, "RootComponent").unwrap_or(0);
        scene_bind.bind_external(&bytes, &pkg, export_id, root)?;
        let mut instance = FActorBinding {
            character: None,
            tick: actor_tick::FActorTickFunction::load(&layers)?,
            input: actor_input::FActorInputBinding::load(&layers)?,
            scene: scene_bind,
            tags: Vec::new(),
            interfaces: Self::interfaces(&layers)?,
            class: class_key,
            fields,
            delegates: BTreeMap::new(),
            timelines: BTreeMap::new(),
        };
        for field in tags {
            if let Some(value) = Self::value(&pkg, &field)? {
                let value =
                    self.coerce_external_field(&pkg, instance.fields.get(&field.name), value)?;
                instance.fields.insert(field.name, value);
            }
        }
        self.classes.insert(class_key, layers);
        self.actor_classes.push((actor_id, class_name.into()));
        self.actors.insert(actor_id, instance);
        Ok(())
    }

    /// Resolve external actor object/asset references into shared handles or ExternalObject values.
    fn coerce_external_field(
        &mut self,
        pkg: &FPackage,
        default: Option<&Value>,
        value: Value,
    ) -> Result<Value, String> {
        let converted = if let Value::Object(index) = value
            && index < 0
            && pkg
                .imports
                .get(index.unsigned_abs() as usize - 1)
                .is_some_and(|imp| {
                    imp.class_name.starts_with("Material")
                        || matches!(
                            imp.class_name.as_str(),
                            "InputMappingContext"
                                | "InputAction"
                                | "TextureRenderTarget2D"
                                | "StaticMesh"
                        )
                }) {
            Value::ExternalObject(
                pkg.imported_package(index)?.unwrap_or_default().into(),
                pkg.object(index)?.into(),
            )
        } else {
            value
        };
        Self::coerce_override(default, converted)
    }

    /// Link all roots against a single package and generated class cache.
    fn link_roots(
        self,
        content: &Path,
        bytes: &[u8],
        partition: &crate::partition::UWorldPartition,
        map: FPackage,
        mut pending: Vec<i32>,
    ) -> Result<Self, String> {
        let level = partition
            .persistent_level
            .as_ref()
            .ok_or("Missing persistent script level")?;
        let lights = &partition.local_lights;

        let owners: BTreeMap<_, _> = level
            .actor_exports
            .iter()
            .copied()
            .enumerate()
            .map(|(i, id)| (id, i))
            .collect();
        let profiles = crate::collision_profile::UCollisionProfile::load(Some(content))
            .map_err(|e| format!("Level collision: {e}"))?;
        let mut linked = self;
        linked.content = content.to_owned();
        for &id in &level.actor_exports {
            let actor =
                ULevel::export(&map, id).map_err(|e| format!("Gameplay actor {id}: {e}"))?;
            let class = map
                .object(actor.class)
                .map_err(|e| format!("Gameplay class {id}: {e}"))?;
            linked.actor_classes.push((id, class.to_owned()));
        }

        while let Some(id) = pending.pop() {
            if linked.actors.contains_key(&id) {
                continue;
            }
            let slot = *owners
                .get(&id)
                .ok_or_else(|| format!("No persistent actor {id}"))?;
            let actor = ULevel::export(&map, id).map_err(|e| format!("Actor {id}: {e}"))?;
            let class = actor.class;
            if class > 0
                && let std::collections::btree_map::Entry::Vacant(entry) =
                    linked.classes.entry(class)
            {
                let export = ULevel::export(&map, class)
                    .map_err(|e| format!("Embedded actor class: {e}"))?;
                if map.object(export.class) != Ok("BlueprintGeneratedClass") {
                    return Err(format!("Unsupported level class {}", export.name));
                }
                let package = FPackage::read(bytes)
                    .map_err(|e| format!("Read embedded class {}: {e}", export.name))?;
                entry.insert(vec![FGeneratedClassData {
                    package_name: export.name.clone(),
                    bytes: bytes.to_vec(),
                    package,
                    owner: class,
                }]);
            }
            let layers = linked
                .class(content, &map, class)
                .map_err(|e| format!("Bind {}: {e}", actor.name))?;
            let mut instance = FActorBinding {
                character: None,
                tick: actor_tick::FActorTickFunction::load(layers)
                    .map_err(|e| format!("Bind actor {id} tick: {e}"))?,
                input: actor_input::FActorInputBinding::load(layers)
                    .map_err(|e| format!("Actor input {id}: {e}"))?,
                scene: scene::FSceneComponentBindings::gather(partition, slot)
                    .map_err(|e| format!("Bind actor {id} transforms: {e}"))?,
                tags: Vec::new(),
                interfaces: Self::interfaces(layers)
                    .map_err(|e| format!("Actor interfaces: {e}"))?,
                class,
                fields: Self::defaults(layers, class > 0)
                    .map_err(|e| format!("Defaults {}: {e}", actor.name))?,
                delegates: BTreeMap::new(),
                timelines: BTreeMap::new(),
            };
            let fields = FPropertyTag::read(bytes, &map, actor)
                .map_err(|e| format!("Actor {} fields: {e}", actor.name))?;
            let root = ULevel::reference(&fields, "RootComponent")
                .map_err(|e| format!("Root of {id}: {e}"))?;
            instance
                .scene
                .bind_hierarchy(bytes, &map, root)
                .map_err(|e| format!("Hierarchy of {id}: {e}"))?;
            for field in fields {
                if field.name == "AutoReceiveInput" {
                    instance.input.auto_receive =
                        actor_input::FActorInputBinding::player_zero(&map, &field)
                            .map_err(|e| format!("Actor input: {e}"))?;
                }
                if field.name == "PrimaryActorTick" {
                    instance
                        .tick
                        .apply(&map, &field)
                        .map_err(|e| format!("Actor {id} tick: {e}"))?;
                }
                if field.name == "Tags" && field.types.get(1).is_some_and(|s| s == "NameProperty") {
                    let mut ar = ue_core::archive::FArchive::new(field.data);
                    let count = ar
                        .count("tags")
                        .map_err(|e| format!("Actor tag count: {e}"))?;
                    for slot in 0..count {
                        instance.tags.push(
                            map.names
                                .resolve(&mut ar)
                                .map_err(|e| format!("Actor tag {slot}: {e}"))?,
                        )
                    }
                }
                if field.types.first().is_some_and(|kind| {
                    matches!(
                        kind.as_str(),
                        "MulticastDelegateProperty"
                            | "MulticastInlineDelegateProperty"
                            | "MulticastSparseDelegateProperty"
                    )
                }) {
                    let listeners = crate::timeline::FScriptDelegate::multicast(&map, &field)
                        .map_err(|e| format!("Actor delegate {}: {e}", field.name))?;
                    pending.extend(listeners.iter().map(|listener| listener.target));
                    instance.delegates.insert(field.name, listeners);
                    continue;
                }
                let Some(value) = Self::value(&map, &field)
                    .map_err(|e| format!("{}.{}: {e}", actor.name, field.name))?
                else {
                    continue;
                };
                if let Value::Array(items) = &value {
                    for entry in items.values() {
                        if let Value::Object(target) = entry
                            && owners.contains_key(target)
                        {
                            let candidate = ULevel::export(&map, *target)
                                .map_err(|e| format!("Actor array {}: {e}", field.name))?;
                            if map
                                .object(candidate.class)
                                .is_ok_and(|kind| kind.ends_with("_C"))
                            {
                                pending.push(*target)
                            }
                        }
                    }
                }
                if let Value::Object(target) = value
                    && target > 0
                {
                    let item = ULevel::export(&map, target)
                        .map_err(|e| format!("Field {}: {e}", field.name))?;
                    let kind = map
                        .object(item.class)
                        .map_err(|e| format!("Class of {}: {e}", item.name))?;
                    if owners.contains_key(&target) && kind.ends_with("_C") {
                        pending.push(target);
                    } else if item.outer == id && kind == "CharacterMovementComponent" {
                        let layers = linked.classes.get(&class).ok_or("No character class")?;
                        instance.character = Some(Box::new(
                            character_script::FPlacedCharacter::load(layers, instance.scene.parent)
                                .map_err(|e| format!("Character {id}: {e}"))?,
                        ));
                    } else if item.outer == id && kind == "SplineComponent" {
                        if let Some(curve) = partition
                            .persistent_level
                            .as_ref()
                            .and_then(|l| l.splines.get(&target))
                        {
                            instance.scene.splines.bind(target, curve.clone());
                        }
                    } else if item.outer == id && kind == "TextRenderComponent" {
                        instance.scene.bind_text(target, &item.name);
                    } else if item.outer == id && kind == "SphereComponent" {
                        let transform = *partition
                            .transforms
                            .get(slot)
                            .ok_or("Missing sphere actor pose")?;
                        let layers = linked.classes.get(&class).ok_or("Missing shape class")?;
                        let sphere = USphereComponent::load(
                            bytes, &map, layers, target, slot, transform, &profiles,
                        )
                        .map_err(|e| format!("Sphere {}: {e}", item.name))?;
                        if let Some(shape) = FOverlapShape::sphere(bytes, &map, &sphere, transform)
                            .map_err(|e| format!("Sphere callbacks {target}: {e}"))?
                        {
                            linked.shapes.push(shape);
                        }
                        linked.spheres.insert(target, sphere);
                    } else if item.outer == id
                        && matches!(kind, "BoxComponent" | "CapsuleComponent")
                    {
                        let transform = *partition
                            .transforms
                            .get(slot)
                            .ok_or("Missing trigger transform")?;
                        let layers = linked.classes.get(&class).ok_or("Missing trigger class")?;
                        let mut shape =
                            FOverlapShape::load(bytes, &map, layers, target, transform, &profiles)
                                .map_err(|e| format!("Bind shape {target}: {e}"))?;
                        if let Some(anchor) = instance.scene.world(shape.parent) {
                            shape.local = shape.pose.relative_to(anchor);
                        }
                        if !linked.shapes.iter().any(|old| old.component == target) {
                            linked.shapes.push(shape);
                        }
                    } else if item.outer == id && kind == "ParticleSystemComponent" {
                        let fields = FPropertyTag::read(bytes, &map, item)
                            .map_err(|e| format!("Particle fields {}: {e}", item.name))?;
                        let root = ULevel::reference(
                            &FPropertyTag::read(bytes, &map, actor)
                                .map_err(|e| format!("Emitter actor: {e}"))?,
                            "RootComponent",
                        )
                        .map_err(|e| format!("Emitter root: {e}"))?;
                        let pose = if target == root {
                            ue_core::transform::FTransform::identity()
                        } else {
                            crate::instanced_static_mesh::FLevelMeshComponent::attachment(
                                bytes,
                                &map,
                                item,
                                root,
                                instance.scene.parent,
                                &fields,
                            )
                            .map_err(|e| format!("Emitter attachment: {e}"))?
                        };
                        instance.scene.bind_effect(target, pose);
                        let layers = linked.classes.get(&class).ok_or("Missing emitter class")?;
                        if let Some((template, auto)) = Self::particle_template(layers, &field.name)
                            .map_err(|e| format!("Effect {}: {e}", item.name))?
                        {
                            let active = fields
                                .iter()
                                .find(|t| t.name == "bAutoActivate")
                                .map_or(auto, |t| t.flags & 16 != 0);
                            instance.scene.activation.insert(target, (active, false));
                            linked.placed.insert(target, (id, template));
                        }
                    } else if item.outer == id && kind == "TimelineComponent" {
                        let tags = FPropertyTag::read(bytes, &map, item)
                            .map_err(|e| format!("Timeline {}: {e}", item.name))?;
                        let tag = tags
                            .iter()
                            .find(|t| t.name == "TheTimeline")
                            .ok_or("Missing serialized timeline")?;
                        let data = linked.classes.get(&class).ok_or("Missing timeline class")?;
                        let timeline = FTimeline::read(&map, tag, data, id)
                            .map_err(|e| format!("Bind timeline {}: {e}", item.name))?;
                        instance.timelines.insert(target, timeline);
                    } else if item.outer == id
                        && matches!(kind, "PointLightComponent" | "SpotLightComponent")
                    {
                        let index = lights
                            .iter()
                            .position(|l| {
                                l.owner == slot && l.component_name.as_deref() == Some(&item.name)
                            })
                            .ok_or_else(|| format!("Missing light {}.{}", actor.name, item.name))?;
                        let fields = FPropertyTag::read(bytes, &map, item)
                            .map_err(|e| format!("Light hierarchy: {e}"))?;
                        let parent = ULevel::reference(&fields, "AttachParent")
                            .map_err(|e| format!("Light attachment: {e}"))?;
                        instance
                            .scene
                            .bind_light(index, parent, lights[index].relative);
                        linked.lights.insert(target, index);
                    } else if kind == "MaterialInstanceDynamic" {
                        linked.materials.insert(target, item.name.clone());
                    }
                }
                let value = if let Value::Object(index) = value
                    && index < 0
                    && map
                        .imports
                        .get(index.unsigned_abs() as usize - 1)
                        .is_some_and(|import| {
                            import.class_name.starts_with("Material")
                                || matches!(
                                    import.class_name.as_str(),
                                    "InputMappingContext"
                                        | "InputAction"
                                        | "TextureRenderTarget2D"
                                        | "StaticMesh"
                                )
                        }) {
                    Value::ExternalObject(
                        map.imported_package(index)
                            .map_err(|e| format!("Material reference: {e}"))?
                            .ok_or("Missing imported material")?
                            .into(),
                        map.object(index)
                            .map_err(|e| format!("Material name: {e}"))?
                            .into(),
                    )
                } else {
                    value
                };
                let value = Self::coerce_override(instance.fields.get(&field.name), value)
                    .map_err(|e| format!("Instance {}.{}: {e}", actor.name, field.name))?;
                instance.fields.insert(field.name, value);
            }
            if let Some(Value::Int(priority)) = instance.fields.get("InputPriority") {
                instance.input.priority = *priority
            }
            instance.input.block =
                matches!(instance.fields.get("bBlockInput"), Some(Value::Bool(true)));
            if class > 0 {
                pending.extend(instance.fields.values().filter_map(|value| match value {
                    Value::Object(target)
                        if *target > 0
                            && owners.contains_key(target)
                            && map.exports.get(*target as usize - 1).is_some_and(|export| {
                                map.object(export.class)
                                    .is_ok_and(|class| class.ends_with("_C"))
                            }) =>
                    {
                        Some(*target)
                    }
                    _ => None,
                }));
                for value in instance.fields.values() {
                    if let Value::Object(target) = value
                        && *target > 0
                        && map.exports.get(*target as usize - 1).is_some_and(|export| {
                            map.object(export.class) == Ok("LevelSequenceActor")
                        })
                        && let std::collections::btree_map::Entry::Vacant(entry) =
                            linked.sequences.entry(*target)
                    {
                        entry.insert(
                            sequence::FLevelSequencePlayer::load(
                                content, bytes, &map, partition, *target,
                            )
                            .map_err(|e| format!("Bind sequence {target}: {e}"))?,
                        );
                    }
                }
            }
            linked.actors.insert(id, instance);
        }
        if linked
            .actors
            .values()
            .any(|actor| !actor.scene.procedural.meshes.is_empty())
        {
            linked.gravity_z = crate::AWorldSettings::script_gravity(bytes, &map, content)
                .map_err(|e| format!("Level gravity: {e}"))?;
        }
        linked.templates = crate::particle_system::FFXSystem::preload(content, &linked.classes)
            .map_err(|e| format!("Level FX: {e}"))?;
        linked.profiles = Some(profiles);
        Ok(linked)
    }

    /// Merge class defaults parent first, before applying map-instance overrides.
    fn defaults(
        layers: &[FGeneratedClassData],
        embedded: bool,
    ) -> Result<BTreeMap<String, Value>, String> {
        let mut fields = BTreeMap::new();
        for layer in layers {
            if layer.package.summary.ue5 < 1002
                && !matches!(layer.package.summary.property_version(), 425 | 498 | 510)
            {
                continue;
            }
            let defaults = layer
                .package
                .class_defaults(&layer.bytes, layer.owner)
                .map_err(|e| format!("CDO {}: {e}", layer.package_name))?;
            let cdo = layer
                .package
                .class_default_object(layer.owner)
                .map_err(|e| format!("Generated defaults: {e}"))?;
            for field in FPropertyTag::read(&layer.bytes, &layer.package, cdo)
                .map_err(|e| format!("Actor default tags: {e}"))?
            {
                if field
                    .types
                    .first()
                    .is_some_and(|kind| kind == "StructProperty")
                    && let Some(value) = Self::value(&layer.package, &field)
                        .map_err(|e| format!("Actor default {}: {e}", field.name))?
                {
                    fields.insert(field.name, value);
                }
            }
            for (name, mut value) in defaults {
                if let Value::Object(id) = value
                    && id != 0
                    && !(embedded && id > 0)
                {
                    let object = layer
                        .package
                        .object(id)
                        .map_err(|e| format!("Default {name}: {e}"))?;
                    let package = if id > 0 {
                        layer.package_name.as_str()
                    } else {
                        layer
                            .package
                            .imported_package(id)
                            .map_err(|e| format!("Default package {id}: {e}"))?
                            .ok_or("No default package")?
                    };
                    value = Value::ExternalObject(package.into(), object.into());
                }
                fields.insert(name, value);
            }
        }
        Ok(fields)
    }

    /// Convert a resaved map's numeric override to the receiving generated property's precision.
    fn coerce_override(default: Option<&Value>, value: Value) -> Result<Value, String> {
        match (default, value) {
            (Some(Value::Float(_)), Value::Double(x)) => {
                let result = x as f32;
                if !result.is_finite() {
                    return Err(format!("Float override outside range {x}"));
                }
                Ok(Value::Float(result))
            }
            (Some(Value::Double(_)), Value::Float(x)) => Ok(Value::Double(x.into())),
            (_, value) => Ok(value),
        }
    }

    /// Decode instance overrides while preserving map package indices for object contexts.
    fn value(map: &FPackage, tag: &FPropertyTag<'_>) -> Result<Option<Value>, String> {
        let result = match tag.types.first().map(String::as_str) {
            Some("ArrayProperty") if tag.types.get(1).is_some_and(|s| s == "ObjectProperty") => {
                let mut input = ue_core::archive::FArchive::new(tag.data);
                let n = input
                    .count("component list")
                    .map_err(|e| format!("Object count: {e}"))?;
                if n != tag.data.len().saturating_sub(4) / 4 || !tag.data.len().is_multiple_of(4) {
                    return Err("Invalid object array payload".into());
                }
                let mut array = core_uobject::frame::FScriptArray::empty("ObjectProperty");
                for i in 0..n {
                    let id = input
                        .i32("object reference")
                        .map_err(|e| format!("Element {i}: {e}"))?;
                    map.object(id)
                        .map_err(|e| format!("Object array entry {i}: {e}"))?;
                    array
                        .insert(i, Value::Object(id))
                        .map_err(|e| format!("Array element {i}: {e}"))?;
                }
                Value::Array(array)
            }
            Some("ObjectProperty") => {
                let id = tag
                    .object_index()
                    .map_err(|e| format!("Instance reference: {e}"))?;
                map.object(id).map_err(|e| format!("Reference {id}: {e}"))?;
                Value::Object(id)
            }
            Some("StructProperty")
                if tag
                    .types
                    .get(1)
                    .is_some_and(|s| s == "Vector" || s == "Vector2D" || s == "Rotator") =>
            {
                actor_input::spatial(tag).map_err(|e| format!("Actor vector: {e}"))?
            }
            Some("BoolProperty") => Value::Bool(tag.flags & 16 != 0),
            Some("ByteProperty" | "EnumProperty") if tag.data.len() == 1 => {
                Value::Int(tag.data[0].into())
            }
            Some("IntProperty") => Value::Int(i32::from_le_bytes(
                tag.data
                    .try_into()
                    .map_err(|e| format!("Integer width: {e}"))?,
            )),
            Some("FloatProperty") => Value::Float(f32::from_le_bytes(
                tag.data
                    .try_into()
                    .map_err(|e| format!("Float width: {e}"))?,
            )),
            Some("DoubleProperty") => Value::Double(f64::from_le_bytes(
                tag.data
                    .try_into()
                    .map_err(|e| format!("Double width: {e}"))?,
            )),
            Some("StrProperty") => Value::String(
                ue_core::archive::FArchive::new(tag.data)
                    .string()
                    .map_err(|e| format!("String {}: {e}", tag.name))?,
            ),
            Some("StructProperty") if tag.types.get(1).is_some_and(|t| t == "LinearColor") => {
                let (channels, tail) = tag.data.as_chunks::<4>();
                if channels.len() != 4 || !tail.is_empty() {
                    return Err(format!("Invalid linear color {}", tag.name));
                }
                Value::Struct(
                    "LinearColor".into(),
                    channels
                        .iter()
                        .map(|v| Value::Float(f32::from_le_bytes(*v)))
                        .collect(),
                )
            }
            Some("StructProperty") if tag.types.get(1).is_some_and(|t| t == "ActorDataLayer") => {
                let nested = FPropertyTag::fields(
                    &mut ue_core::archive::FArchive::new(tag.data),
                    &map.names,
                    map.summary.property_version(),
                )
                .map_err(|e| format!("ActorDataLayer {}: {e}", tag.name))?;
                let layer_name = nested
                    .iter()
                    .find(|t| t.name == "Name")
                    .map(|t| {
                        map.names
                            .resolve(&mut ue_core::archive::FArchive::new(t.data))
                    })
                    .transpose()
                    .map_err(|e| format!("ActorDataLayer name: {e}"))?
                    .unwrap_or_else(|| "None".into());
                Value::Struct("ActorDataLayer".into(), vec![Value::Name(layer_name)])
            }
            Some("NameProperty") => Value::Name(
                map.names
                    .resolve(&mut ue_core::archive::FArchive::new(tag.data))
                    .map_err(|e| format!("Name field: {e}"))?,
            ),
            _ => return Ok(None),
        };
        Ok(Some(result))
    }

    /// Recover implemented Blueprint interfaces from inherited class descriptions.
    fn interfaces(layers: &[FGeneratedClassData]) -> Result<Vec<String>, String> {
        let mut result = Vec::new();
        for layer in layers {
            let package = &layer.package;
            if package.summary.ue5 < 1002
                && !matches!(package.summary.property_version(), 425 | 498)
            {
                continue;
            }
            for export in package
                .exports
                .iter()
                .filter(|e| package.object(e.class) == Ok("Blueprint"))
            {
                let tags = FPropertyTag::read(&layer.bytes, package, export)
                    .map_err(|e| format!("Interface metadata: {e}"))?;
                if let Some(entries) = tags.iter().find(|t| t.name == "ImplementedInterfaces") {
                    for row in entries
                        .structures(
                            &package.names,
                            package.summary.property_version(),
                            "BPInterfaceDescription",
                        )
                        .map_err(|e| format!("Interface list: {e}"))?
                    {
                        let id = ULevel::reference(&row, "Interface")
                            .map_err(|e| format!("Interface class: {e}"))?;
                        result.push(
                            package
                                .object(id)
                                .map_err(|e| format!("Interface {id}: {e}"))?
                                .into(),
                        );
                    }
                }
            }
        }
        Ok(result)
    }

    /// Expose linked primitives for scene queries and collision visualization.
    pub fn spheres(&self) -> impl Iterator<Item = &USphereComponent> {
        self.spheres.values()
    }

    /// Share linked function bodies while allocating independent persistent frames per actor.
    pub fn instantiate<'a>(
        &'a self,
        components: &'a mut [ULocalLightComponent],
    ) -> Result<FLevelScriptRuntime<'a>, String> {
        let mut classes = BTreeMap::new();
        for (&index, layers) in &self.classes {
            let mut linked = Vec::new();
            for data in layers {
                let class = FScriptClass::load(&data.package, &data.bytes, data.owner)
                    .map_err(|e| format!("Link {}: {e}", data.package_name))?;
                linked.push(class);
            }
            classes.insert(index, linked);
        }
        let actors = self
            .actors
            .iter()
            .map(|(&index, data)| {
                (
                    index,
                    FScriptActor {
                        destroyed: false,
                        flushing: false,
                        callbacks: Vec::new(),
                        removed: Default::default(),
                        latent: Default::default(),
                        begun: false,
                        data: data.clone(),
                        frames: (0..self.classes[&data.class].len())
                            .map(|_| FPersistentUberGraphFrame::default())
                            .collect(),
                    },
                )
            })
            .collect();
        let ticks = self
            .actors
            .iter()
            .filter_map(|(&id, actor)| {
                classes[&actor.class]
                    .iter()
                    .any(|layer| layer.implements("ReceiveTick"))
                    .then_some(id)
            })
            .collect();
        Ok(FLevelScriptRuntime {
            frame: 0,
            random: 0,
            overlaps: Default::default(),
            delta_seconds: 0.,
            next_component: i32::MAX,
            shapes: &self.shapes,
            touching: Default::default(),
            ticks,
            input: Default::default(),
            view_mode: None,
            templates: &self.templates,
            sequences: self.sequences.clone(),
            input_content: &self.content,
            sequence_defaults: &self.sequences,
            pointer: &self.pointer,
            placed: &self.placed,
            systems: Default::default(),
            actor_classes: &self.actor_classes,
            sources: &self.classes,
            particles: Default::default(),
            script_materials: crate::mesh::script_material::FScriptMaterials::open(&self.content)
                .map_err(|e| format!("Level material cache: {e}"))?,
            profiles: self.profiles.as_ref(),
            gravity_z: self.gravity_z,
            actors,
            initial_actors: &self.actors,
            classes,
            spheres: &self.spheres,
            lights: &self.lights,
            materials: &self.materials,
            components,
            parameters: BTreeMap::new(),
            render_targets: Default::default(),
            rt_assets: Default::default(),
            canvases: Default::default(),
            runtime_materials: Default::default(),
            runtime_programs: Default::default(),
            mesh_overrides: Default::default(),
            streaming_levels: Default::default(),
            data_layer_manager: None,
        })
    }
}

impl FLevelScriptRuntime<'_> {
    /// Look up a gameplay tag on the placed actor.
    pub fn actor_has_tag(&self, id: i32, name: &str) -> bool {
        self.actors
            .get(&id)
            .is_some_and(|a| a.data.tags.iter().any(|t| t.eq_ignore_ascii_case(name)))
    }

    /// Test interface identity against the actor's complete inherited class list.
    pub fn implements_interface(&self, id: i32, name: &str) -> bool {
        self.actors.get(&id).is_some_and(|actor| {
            actor
                .data
                .interfaces
                .iter()
                .any(|n| n.eq_ignore_ascii_case(name))
        })
    }

    /// Dispatch a synchronous event, retaining one persistent graph frame per placed actor.
    pub fn process_event(&mut self, id: i32, name: &str, args: &[Value]) -> Result<Value, String> {
        self.process_event_mut(id, name, &mut args.to_vec())
            .map_err(|e| format!("Event {name}: {e}"))
    }

    /// Dispatch an interface call with writable output arguments.
    pub fn process_event_mut(
        &mut self,
        id: i32,
        name: &str,
        args: &mut [Value],
    ) -> Result<Value, String> {
        self.process_world_event(None, id, name, args)
            .map_err(|e| format!("Dispatch {name}: {e}"))
    }

    /// Expose collision and component bounds only during synchronous world callbacks.
    pub fn process_world_event(
        &mut self,
        world: Option<&crate::UWorld>,
        id: i32,
        name: &str,
        args: &mut [Value],
    ) -> Result<Value, String> {
        let mut receiver = actor_script::FActorReceiver {
            world,
            sequences: &mut self.sequences,
            random: &mut self.random,
            overlaps: &self.overlaps,
            delta_seconds: self.delta_seconds,
            next_component: &mut self.next_component,
            actor_classes: self.actor_classes,
            profiles: self.profiles,
            sources: self.sources,
            particles: &mut self.particles,
            input: &mut self.input,
            view_mode: &mut self.view_mode,
            id,
            actors: &mut self.actors,
            classes: &self.classes,
            lights: self.lights,
            components: self.components,
            materials: self.materials,
            script_materials: &mut self.script_materials,
            parameters: &mut self.parameters,
            render_targets: &mut self.render_targets,
            rt_assets: &mut self.rt_assets,
            canvases: &mut self.canvases,
            runtime_materials: &mut self.runtime_materials,
            runtime_programs: &mut self.runtime_programs,
            mesh_overrides: &mut self.mesh_overrides,
            streaming_levels: &mut self.streaming_levels,
            data_layer_manager: &mut self.data_layer_manager,
            input_content: self.input_content,
            stack: Vec::new(),
        };
        receiver
            .dispatch(id, name, args)
            .map_err(|e| format!("Level script event: {e}"))
    }

    /// Evaluate active timelines before dispatching callbacks that can change playback.
    pub fn tick(&mut self, seconds: f32) -> Result<(), String> {
        self.set_frame_delta(seconds)
            .map_err(|e| format!("Level tick: {e}"))?;
        self.input.advance_messages(seconds);
        for actor in self.actors.values_mut().filter(|a| !a.destroyed) {
            actor.data.scene.procedural.advance(seconds, self.gravity_z);
        }
        for player in self.sequences.values_mut() {
            player
                .tick(seconds)
                .map_err(|e| format!("Sequence tick: {e}"))?
        }
        self.tick_actors(seconds)
            .map_err(|e| format!("Level actor frame: {e}"))?;
        let mut pending = Vec::new();
        for (&id, actor) in &mut self.actors {
            if actor.destroyed {
                continue;
            }
            for (&index, timeline) in &mut actor.data.timelines {
                timeline
                    .tick(seconds, &mut actor.data.fields, &mut pending)
                    .map_err(|e| format!("Actor {id} timeline {index}: {e}"))?;
            }
        }
        for (delegate, args) in pending {
            if self
                .actors
                .get(&delegate.target)
                .is_some_and(|a| a.destroyed)
            {
                continue;
            }
            self.process_event(delegate.target, &delegate.method, &args)
                .map_err(|e| format!("Timeline callback: {e}"))?;
        }
        for actor in self.actors.values() {
            actor
                .data
                .scene
                .update_lights(self.components)
                .map_err(|e| format!("Move attached lights: {e}"))?;
        }
        self.refresh_overlaps(true)
            .map_err(|e| format!("Moving triggers: {e}"))?;
        self.update_placed(seconds)
            .map_err(|e| format!("Placed particle systems: {e}"))?;
        self.particles.publish();
        self.particles
            .fx
            .tick(seconds, &self.particles.frame, self.templates)
            .map_err(|e| format!("Level effects: {e}"))?;
        Ok(())
    }

    /// Read the original Blueprint emitter requests produced by this frame's timeline events.
    pub fn particle_spawns(&self) -> &[FParticleSystemSpawn] {
        &self.particles.frame
    }

    /// Return Niagara components created by the last actor update.
    pub fn system_attachments(&self) -> &[FNiagaraAttachment] {
        &self.particles.attached
    }

    /// Query a linked mesh component using its map export index.
    pub fn component_transform(&self, id: i32) -> Option<ue_core::transform::FTransform> {
        self.actors
            .values()
            .filter(|a| !a.destroyed && !a.removed.contains(&id))
            .find_map(|actor| actor.data.scene.world(id))
            .or_else(|| self.sequences.values().find_map(|player| player.world(id)))
    }

    /// Test whether the actor is still registered for gameplay.
    pub fn actor_alive(&self, id: i32) -> bool {
        self.actors.get(&id).is_some_and(|a| !a.destroyed)
    }

    /// Clear dynamic parameter overrides and recover the lights captured before BeginPlay.
    pub fn reset_components(&mut self, initial: &[ULocalLightComponent]) -> Result<(), String> {
        if initial.len() != self.components.len() {
            return Err("Changed level light count".into());
        }
        for &index in self.lights.values() {
            self.components[index].clone_from(&initial[index])
        }
        self.input.reset();
        self.sequences.clone_from(self.sequence_defaults);
        self.frame = 0;
        self.delta_seconds = 0.;
        self.next_component = i32::MAX;
        self.systems.clear();
        self.view_mode = None;
        self.touching.clear();
        self.random = 0;
        self.overlaps = Default::default();
        self.particles.reset();
        for (&id, actor) in &mut self.actors {
            actor.latent.remove_actions_for_object();
            actor.destroyed = false;
            actor.removed.clear();
            actor.callbacks.clear();
            actor.flushing = false;
            actor.begun = false;
            actor.data.clone_from(
                self.initial_actors
                    .get(&id)
                    .ok_or("Missing initial actor")?,
            );
            for frame in &mut actor.frames {
                *frame = Default::default()
            }
            actor.data.scene.reset()
        }
        for overrides in self.parameters.values_mut() {
            overrides.clear()
        }
        self.render_targets.clear();
        self.rt_assets.clear();
        self.canvases.clear();
        self.runtime_materials.clear();
        self.mesh_overrides.clear();
        Ok(())
    }

    /// Commit scripted light and material state to the matching render world.
    pub fn publish(
        &self,
        world: &mut crate::UWorld,
    ) -> Result<crate::mesh::FMaterialUpdateContext, String> {
        for actor in self.actors.values().filter(|a| a.data.class < 0) {
            world
                .retire_actor(actor.data.scene.slot, actor.destroyed)
                .map_err(|e| format!("Update scene registration: {e}"))?;
        }
        let partition = world
            .partition
            .as_mut()
            .ok_or("No active world partition")?;
        for &index in self.lights.values() {
            let light = self.components.get(index).ok_or("Missing script light")?;
            let live = partition
                .local_lights
                .get(index)
                .ok_or("Missing scene light")?;
            if live.owner != light.owner || live.component_name != light.component_name {
                return Err(format!("World changed for component {index}"));
            }
        }
        if let Some(scene) = world.geometry.as_mut() {
            for player in self.sequences.values() {
                player
                    .publish(scene)
                    .map_err(|e| format!("Publish sequence: {e}"))?
            }
            for actor in self.actors.values().filter(|a| !a.destroyed) {
                actor
                    .data
                    .scene
                    .publish_actor(scene, &actor.removed)
                    .map_err(|e| format!("Scene component update: {e}"))?
            }
        }
        let updates = world
            .geometry
            .as_mut()
            .map(|scene| self.update_materials(scene))
            .transpose()
            .map_err(|e| format!("Publish material bindings: {e}"))?
            .unwrap_or_default();
        let retired: std::collections::BTreeSet<_> = self
            .actors
            .values()
            .filter(|a| a.destroyed)
            .map(|a| a.data.scene.slot)
            .collect();
        for &index in self.lights.values() {
            let light = &self.components[index];
            let live = &mut partition.local_lights[index];
            live.relative = light.relative;
            live.intensity = light.intensity;
            live.color = light.color;
            live.attenuation_radius = light.attenuation_radius;
            live.visible = light.visible && !retired.contains(&light.owner);
        }
        world.sprite_lights.clear();
        world.sprite_lights.extend(
            self.sprite_batches()
                .flat_map(|batch| batch.particles.iter().filter_map(|p| p.light)),
        );
        world.mesh_particles.clear();
        world
            .mesh_particles
            .extend_from_slice(self.particles.fx.particles());
        partition.streaming_levels = self.streaming_levels.clone();
        if let Some(mgr) = &self.data_layer_manager {
            partition.data_layer_manager = Some(mgr.clone());
        }
        world.apply_data_layer_visibility();
        Ok(updates)
    }

    /// Seed runtime streaming sublevels and DataLayers state from a loaded UWorld.
    pub fn bind_world(&mut self, world: &crate::UWorld) {
        if let Some(partition) = &world.partition {
            self.streaming_levels = partition.streaming_levels.clone();
            self.data_layer_manager = partition.data_layer_manager.clone();
        }
    }

    /// Return linked actor identifiers sorted in insertion order.
    pub fn actor_ids(&self) -> Vec<i32> {
        self.actors.keys().copied().collect()
    }

    /// Inspect a live render target instance created or loaded during Blueprint execution.
    pub fn render_target(
        &self,
        id: i32,
    ) -> Option<&crate::texture_render_target_2d::UTextureRenderTarget2D> {
        self.render_targets.get(&id)
    }

    /// Look up a cached asset-backed render target by its mounted package path.
    pub fn render_target_by_path(
        &self,
        package: &str,
    ) -> Option<&crate::texture_render_target_2d::UTextureRenderTarget2D> {
        let id = self
            .rt_assets
            .iter()
            .find_map(|(k, &v)| k.eq_ignore_ascii_case(package).then_some(v))?;
        self.render_targets.get(&id)
    }

    /// Inspect the runtime DataLayer manager after scripted button or subsystem calls.
    pub fn data_layer_manager(&self) -> Option<&crate::data_layer_manager::UDataLayerManager> {
        self.data_layer_manager.as_ref()
    }

    /// Inspect the runtime streaming sublevel states after LoadStreamLevel calls.
    pub fn streaming_levels(&self) -> &[crate::level_streaming::ULevelStreaming] {
        &self.streaming_levels
    }

    /// Inspect runtime static mesh overrides applied via StaticMeshComponent::SetStaticMesh.
    pub fn mesh_override(&self, actor_id: i32, component_id: i32) -> Option<&str> {
        self.mesh_overrides
            .get(&(actor_id, component_id))
            .map(String::as_str)
    }

    /// Update a placed text component by its actor and map export.
    pub fn set_component_text(
        &mut self,
        actor: i32,
        component: i32,
        value: &str,
    ) -> Result<(), String> {
        let owner = self
            .actors
            .get_mut(&actor)
            .ok_or_else(|| format!("No text owner {actor}"))?;
        owner
            .data
            .scene
            .set_text(component, value)
            .map_err(|e| format!("Set text on actor {actor}: {e}"))
    }

    /// Query the tick state after overlap delegates or other Blueprint calls.
    pub fn actor_tick_enabled(&self, id: i32) -> Option<bool> {
        self.actors.get(&id).map(|a| a.data.tick.enabled)
    }

    /// Inspect a live component through its owning map export.
    pub fn light(&self, id: i32) -> Option<&ULocalLightComponent> {
        self.components.get(*self.lights.get(&id)?)
    }

    /// Expose per-instance shader parameter overrides keyed by map export.
    pub fn material_parameters(&self) -> &BTreeMap<i32, BTreeMap<String, Value>> {
        &self.parameters
    }
}
