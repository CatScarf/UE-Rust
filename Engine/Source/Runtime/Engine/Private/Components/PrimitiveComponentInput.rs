use super::{FLevelScriptRuntime, FScriptTraceHit};
use crate::{camera_component::UCameraComponent, timeline::FScriptDelegate};
use core_uobject::{
    frame::{FGeneratedClassData, Value},
    package::FPackage,
    property::FPropertyTag,
};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct FPointerBindings {
    events: BTreeMap<i32, BTreeMap<String, Vec<FScriptDelegate>>>,
    cameras: BTreeMap<i32, (UCameraComponent, ue_core::transform::FTransform)>,
}

impl FPointerBindings {
    /// Resolve native actors and components without requiring a generated owner class.
    pub(super) fn gather(
        &mut self,
        content: &std::path::Path,
        bytes: &[u8],
        map: &FPackage,
        partition: &crate::partition::UWorldPartition,
        roots: &mut Vec<i32>,
    ) -> Result<(), String> {
        for (i, e) in map.exports.iter().enumerate() {
            let id = i as i32 + 1;
            let camera = map.object(e.class) == Ok("CameraComponent")
                && e.outer > 0
                && map
                    .exports
                    .get(e.outer as usize - 1)
                    .is_some_and(|owner| map.object(owner.class) == Ok("CameraActor"));
            if !camera
                && !matches!(
                    map.object(e.class),
                    Ok("StaticMeshComponent"
                        | "StaticMeshActor"
                        | "SkeletalMeshComponent"
                        | "BoxComponent"
                        | "SphereComponent"
                        | "CapsuleComponent")
                )
                && !map.object(e.class).is_ok_and(|k| k.ends_with("_C"))
            {
                continue;
            }
            let tags = FPropertyTag::read(bytes, map, e)
                .map_err(|err| format!("Pointer target {}: {err}", e.name))?;
            if camera {
                if let Some(mut lens) = UCameraComponent::read(map, None, &tags)
                    .map_err(|err| format!("Camera {}: {err}", e.name))?
                {
                    lens.post_process
                        .resolve_exposure_curve(map, bytes, |package| {
                            let relative = package.strip_prefix("/Game/").ok_or_else(|| {
                                format!("Unresolved camera curve mount {package}")
                            })?;
                            if relative
                                .split('/')
                                .any(|part| part.is_empty() || part.contains(['.', ':', '\\']))
                            {
                                return Err(format!("Invalid camera curve package {package}"));
                            }
                            Ok(content.join(relative).with_extension("uasset"))
                        })
                        .map_err(|err| format!("Camera curve {}: {err}", e.name))?;
                    let parent = super::ULevel::reference(&tags, "AttachParent")
                        .map_err(|err| format!("Camera attachment: {err}"))?;
                    let anchor = if parent > 0 {
                        let slot = partition
                            .persistent_level
                            .as_ref()
                            .and_then(|level| {
                                level
                                    .actor_exports
                                    .iter()
                                    .position(|actor| *actor == e.outer)
                            })
                            .ok_or("Camera owner is absent")?;
                        *partition
                            .transforms
                            .get(slot)
                            .ok_or("Missing camera actor pose")?
                    } else {
                        ue_core::transform::FTransform::identity()
                    };
                    self.cameras.insert(e.outer, (lens, anchor));
                }
                continue;
            }
            for field in tags {
                if !matches!(
                    field.name.as_str(),
                    "OnClicked" | "OnReleased" | "OnBeginCursorOver" | "OnEndCursorOver"
                ) {
                    continue;
                }
                let listeners = FScriptDelegate::multicast(map, &field)
                    .map_err(|err| format!("Pointer event {}.{}: {err}", e.name, field.name))?;
                roots.extend(
                    listeners
                        .iter()
                        .map(|l| l.target)
                        .filter(|target| *target > 0),
                );
                self.events
                    .entry(id)
                    .or_default()
                    .insert(field.name, listeners);
            }
        }
        Ok(())
    }
}

#[derive(Default, Clone, Copy)]
pub(super) struct FPointerState {
    pub show: bool,
    pub click: bool,
    pub hover: bool,
    pub default_cursor: i32,
    pub cursor: i32,
    pub view: Option<i32>,
    pub current: Option<(i32, i32)>,
    pub complex: Option<FScriptTraceHit>,
    pub simple: Option<FScriptTraceHit>,
}

impl FPointerState {
    /// Read controller flags from the inheritance chain in parent-first order.
    fn read(layers: &[FGeneratedClassData]) -> Result<Self, String> {
        let mut settings = Self {
            default_cursor: 1,
            cursor: 1,
            ..Default::default()
        };
        for layer in layers {
            let package = &layer.package;
            let cdo = package
                .class_default_object(layer.owner)
                .map_err(|e| format!("Controller CDO: {e}"))?;
            for tag in FPropertyTag::read(&layer.bytes, package, cdo)
                .map_err(|e| format!("Controller flags: {e}"))?
            {
                let enabled = tag.flags & 16 != 0;
                match tag.name.as_str() {
                    "bShowMouseCursor" => settings.show = enabled,
                    "bEnableMouseOverEvents" => settings.hover = enabled,
                    "bEnableClickEvents" => settings.click = enabled,
                    "DefaultMouseCursor" if tag.data.len() == 1 => {
                        settings.default_cursor = i32::from(tag.data[0])
                    }
                    _ => {}
                }
            }
        }
        settings.cursor = settings.default_cursor;
        Ok(settings)
    }

    /// Expose controller properties to Blueprint member expressions.
    pub(super) fn get(&self, name: &str) -> Option<Value> {
        Some(match name {
            "bShowMouseCursor" => Value::Bool(self.show),
            "bEnableMouseOverEvents" => Value::Bool(self.hover),
            "bEnableClickEvents" => Value::Bool(self.click),
            "DefaultMouseCursor" => Value::Int(self.default_cursor),
            "CurrentMouseCursor" => Value::Int(self.cursor),
            _ => return None,
        })
    }

    /// Apply a controller write immediately so subsequent dispatch respects the new flags.
    pub(super) fn set(&mut self, name: &str, value: Value) -> Result<(), String> {
        match (name, value) {
            ("bShowMouseCursor", Value::Bool(v)) => self.show = v,
            ("bEnableClickEvents", Value::Bool(v)) => self.click = v,
            ("bEnableMouseOverEvents", Value::Bool(v)) => self.hover = v,
            ("DefaultMouseCursor", Value::Int(v)) => self.default_cursor = v,
            ("CurrentMouseCursor", Value::Int(v)) => self.cursor = v,
            (field, v) => return Err(format!("Unsupported controller write {field}={v:?}")),
        }
        Ok(())
    }
}

impl FLevelScriptRuntime<'_> {
    /// Install the active controller defaults before the level receives BeginPlay.
    pub fn bind_pointer(&mut self, layers: &[FGeneratedClassData]) -> Result<(), String> {
        self.input.pointer =
            FPointerState::read(layers).map_err(|e| format!("Bind local cursor: {e}"))?;
        Ok(())
    }

    /// Report the most recent visibility hit for gameplay and player diagnostics.
    pub fn pointer_hit(&self) -> Option<FScriptTraceHit> {
        self.input.pointer.complex
    }

    /// Determine whether the viewport should accept absolute mouse coordinates.
    pub fn show_cursor(&self) -> bool {
        self.input.pointer.show
    }

    /// Return the active EMouseCursor value after gameplay callbacks.
    pub fn current_cursor(&self) -> i32 {
        self.input.pointer.cursor
    }

    /// Resolve an immediate SetViewTargetWithBlend to the placed camera lens.
    pub fn target_camera(&self) -> Option<&UCameraComponent> {
        self.pointer
            .cameras
            .get(&self.input.pointer.view?)
            .map(|(lens, _)| lens)
    }

    /// Use the map component's world frame for both projection and hit testing.
    pub fn target_view(&self) -> Option<crate::FLevelViewportInfo> {
        self.pointer
            .cameras
            .get(&self.input.pointer.view?)
            .map(|(lens, anchor)| lens.actor_view(*anchor))
    }

    /// Execute multicast bindings in reverse registration order and recheck object lifetimes.
    fn notify_pointer(
        &mut self,
        id: i32,
        event: &str,
        extra: Option<&Value>,
    ) -> Result<(), String> {
        let Some(events) = self.pointer.events.get(&id).and_then(|map| map.get(event)) else {
            return Ok(());
        };
        let mut args = vec![Value::Object(id)];
        args.extend(extra.cloned());
        for listener in events.iter().rev() {
            if !self.actor_alive(listener.target) {
                continue;
            }
            self.process_event(listener.target, &listener.method, &args)
                .map_err(|e| format!("Pointer {id}.{event} -> {}: {e}", listener.method))?;
        }
        Ok(())
    }

    /// End the previous component first and suppress owner events between sibling components.
    fn change_hover(&mut self, next: Option<(i32, i32)>) -> Result<(), String> {
        let previous = self.input.pointer.current;
        if previous == next {
            return Ok(());
        }
        let changed = previous.map(|p| p.0) != next.map(|p| p.0);
        if let Some((owner, component)) = previous {
            self.notify_pointer(component, "OnEndCursorOver", None)
                .map_err(|e| format!("Leave component: {e}"))?;
            if changed {
                self.notify_pointer(owner, "OnEndCursorOver", None)
                    .map_err(|e| format!("Leave actor: {e}"))?
            }
        }
        if let Some((owner, component)) = next {
            if changed {
                self.notify_pointer(owner, "OnBeginCursorOver", None)
                    .map_err(|e| format!("Enter actor: {e}"))?
            }
            self.notify_pointer(component, "OnBeginCursorOver", None)
                .map_err(|e| format!("Enter component: {e}"))?;
        }
        self.input.pointer.current = next;
        Ok(())
    }

    /// Trace both mesh and simple collision for the active controller's visibility queries.
    pub fn update_pointer(
        &mut self,
        world: &crate::UWorld,
        ray: Option<([f64; 3], [f64; 3])>,
    ) -> Result<(), String> {
        let trace = |complex| match ray {
            Some((start, end)) => self.trace_world(world, start, end, 0, complex, |id| {
                self.actors.get(&id).is_none_or(|a| !a.destroyed)
            }),
            None => Ok(None),
        };
        let complex = trace(true).map_err(|e| format!("Pointer mesh: {e}"))?;
        let simple = trace(false).map_err(|e| format!("Pointer shapes: {e}"))?;
        self.input.pointer.complex = complex;
        self.input.pointer.simple = simple;
        if self.input.pointer.hover {
            self.change_hover(complex.map(|h| (h.actor, h.component)))
                .map_err(|e| format!("Mouse over: {e}"))?
        }
        Ok(())
    }

    /// Deliver a button edge to the primitive under the cursor and its owner.
    pub fn pointer_button(&mut self, key: &str, pressed: bool) -> Result<bool, String> {
        let state = &self.input.pointer;
        if !state.click || key != "LeftMouseButton" {
            return Ok(false);
        }
        let hit = if state.hover {
            state.current
        } else {
            state.complex.map(|h| (h.actor, h.component))
        };
        let Some((owner, component)) = hit else {
            return Ok(false);
        };
        let button = Value::Struct("Key".into(), vec![Value::Name(key.into())]);
        let event = if pressed { "OnClicked" } else { "OnReleased" };
        self.notify_pointer(owner, event, Some(&button))
            .map_err(|e| format!("Actor click: {e}"))?;
        self.notify_pointer(component, event, Some(&button))
            .map_err(|e| format!("Component click: {e}"))?;
        Ok(true)
    }
}
