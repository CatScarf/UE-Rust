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

#[path = "ActorScript.rs"]
mod actor_script;

#[derive(Default)]
pub struct FLevelScriptBindings {
    classes: BTreeMap<i32, FGeneratedClassData>,
    actors: BTreeMap<i32, FActorBinding>,
    lights: BTreeMap<i32, usize>,
    materials: BTreeMap<i32, String>,
}

#[derive(Clone)]
struct FActorBinding {
    class: i32,
    fields: BTreeMap<String, Value>,
    timelines: BTreeMap<i32, FTimeline>,
}

struct FScriptActor {
    data: FActorBinding,
    frame: FPersistentUberGraphFrame,
}

pub struct FLevelScriptRuntime<'a> {
    classes: BTreeMap<i32, FScriptClass<'a>>,
    actors: BTreeMap<i32, FScriptActor>,
    lights: &'a BTreeMap<i32, usize>,
    components: &'a mut [ULocalLightComponent],
    materials: &'a BTreeMap<i32, String>,
    parameters: BTreeMap<i32, BTreeMap<String, Value>>,
}

impl FLevelScriptBindings {
    /// Resolve an imported generated class once per map, independently of actor instance state.
    fn class(
        &mut self,
        content: &Path,
        map: &FPackage,
        index: i32,
    ) -> Result<&FGeneratedClassData, String> {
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
            let (bytes, package, owner) = class
                .load(content)
                .map_err(|e| format!("Generated class {name}: {e}"))?;
            slot.insert(FGeneratedClassData {
                package_name,
                bytes,
                package,
                owner,
            });
        }
        self.classes
            .get(&index)
            .ok_or_else(|| format!("Missing linked class {index}"))
    }

    /// Bind a selected level actor and the other placed actors referenced by its object fields.
    pub fn link(
        content: &Path,
        bytes: &[u8],
        level: &ULevel,
        lights: &[ULocalLightComponent],
        root: i32,
    ) -> Result<Self, String> {
        let map = FPackage::read(bytes).map_err(|e| format!("Read level script map: {e}"))?;
        let owners: BTreeMap<_, _> = level
            .actor_exports
            .iter()
            .copied()
            .enumerate()
            .map(|(i, id)| (id, i))
            .collect();
        let mut linked = Self::default();
        let mut pending = vec![root];
        while let Some(id) = pending.pop() {
            if linked.actors.contains_key(&id) {
                continue;
            }
            let slot = *owners
                .get(&id)
                .ok_or_else(|| format!("No persistent actor {id}"))?;
            let actor = ULevel::export(&map, id).map_err(|e| format!("Actor {id}: {e}"))?;
            let class = actor.class;
            linked
                .class(content, &map, class)
                .map_err(|e| format!("Bind {}: {e}", actor.name))?;
            let mut instance = FActorBinding {
                class,
                fields: BTreeMap::new(),
                timelines: BTreeMap::new(),
            };
            for field in FPropertyTag::read(bytes, &map, actor)
                .map_err(|e| format!("Actor {} fields: {e}", actor.name))?
            {
                let Some(value) = Self::value(&map, &field)
                    .map_err(|e| format!("{}.{}: {e}", actor.name, field.name))?
                else {
                    continue;
                };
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
                        linked.lights.insert(target, index);
                    } else if kind == "MaterialInstanceDynamic" {
                        linked.materials.insert(target, item.name.clone());
                    }
                }
                instance.fields.insert(field.name, value);
            }
            linked.actors.insert(id, instance);
        }
        Ok(linked)
    }

    /// Decode instance overrides while preserving map package indices for object contexts.
    fn value(map: &FPackage, tag: &FPropertyTag<'_>) -> Result<Option<Value>, String> {
        let result = match tag.types.first().map(String::as_str) {
            Some("ObjectProperty") => {
                let id = tag
                    .object_index()
                    .map_err(|e| format!("Instance reference: {e}"))?;
                map.object(id).map_err(|e| format!("Reference {id}: {e}"))?;
                Value::Object(id)
            }
            Some("BoolProperty") => Value::Bool(tag.flags & 16 != 0),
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
            Some("NameProperty") => Value::Name(
                map.names
                    .resolve(&mut ue_core::archive::FArchive::new(tag.data))
                    .map_err(|e| format!("Name field: {e}"))?,
            ),
            _ => return Ok(None),
        };
        Ok(Some(result))
    }

    /// Share linked function bodies while allocating independent persistent frames per actor.
    pub fn instantiate<'a>(
        &'a self,
        components: &'a mut [ULocalLightComponent],
    ) -> Result<FLevelScriptRuntime<'a>, String> {
        let mut classes = BTreeMap::new();
        for (&index, data) in &self.classes {
            let class = FScriptClass::load(&data.package, &data.bytes, data.owner)
                .map_err(|e| format!("Link {}: {e}", data.package_name))?;
            classes.insert(index, class);
        }
        let actors = self
            .actors
            .iter()
            .map(|(&index, data)| {
                (
                    index,
                    FScriptActor {
                        data: data.clone(),
                        frame: FPersistentUberGraphFrame::default(),
                    },
                )
            })
            .collect();
        Ok(FLevelScriptRuntime {
            actors,
            classes,
            lights: &self.lights,
            materials: &self.materials,
            components,
            parameters: BTreeMap::new(),
        })
    }
}

impl FLevelScriptRuntime<'_> {
    /// Dispatch a synchronous event, retaining one persistent graph frame per placed actor.
    pub fn process_event(&mut self, id: i32, name: &str, args: &[Value]) -> Result<Value, String> {
        let mut receiver = actor_script::FActorReceiver {
            id,
            actors: &mut self.actors,
            classes: &self.classes,
            lights: self.lights,
            components: self.components,
            materials: self.materials,
            parameters: &mut self.parameters,
            stack: Vec::new(),
        };
        receiver
            .dispatch(id, name, args)
            .map_err(|e| format!("Level script event: {e}"))
    }

    /// Evaluate active timelines before dispatching callbacks that can change playback.
    pub fn tick(&mut self, seconds: f32) -> Result<(), String> {
        if !seconds.is_finite() || seconds < 0. {
            return Err(format!("Invalid timeline delta {seconds}"));
        }
        let mut pending = Vec::new();
        for (&id, actor) in &mut self.actors {
            for (&index, timeline) in &mut actor.data.timelines {
                timeline
                    .tick(seconds, &mut actor.data.fields, &mut pending)
                    .map_err(|e| format!("Actor {id} timeline {index}: {e}"))?;
            }
        }
        for (delegate, args) in pending {
            self.process_event(delegate.target, &delegate.method, &args)
                .map_err(|e| format!("Timeline callback: {e}"))?;
        }
        Ok(())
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
