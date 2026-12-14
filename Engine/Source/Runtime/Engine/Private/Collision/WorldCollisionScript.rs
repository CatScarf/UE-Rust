use super::FLevelScriptRuntime;
use crate::{pawn::controller::FHitResult, sphere_component::ECollisionResponse};
use core_uobject::frame::Value;
use ue_core::transform::FVector;

#[derive(Clone, Copy)]
pub struct FScriptTraceHit {
    pub actor: i32,
    pub component: i32,
    pub result: FHitResult,
    pub initial_overlap: bool,
    pub item: i32,
    pub face: i32,
}

impl FScriptTraceHit {
    /// Marshal the native hit into the reflected interface parameter.
    pub fn value(self) -> Value {
        let mut result = self
            .result
            .placed(self.actor, self.component, self.initial_overlap);
        if let Value::Struct(_, fields) = &mut result {
            fields[13] = Value::Int(self.item);
            fields[15] = Value::Int(self.face);
        }
        result
    }
}

impl FLevelScriptRuntime<'_> {
    /// Merge Blueprint shape hits with the active world's mesh query using segment time.
    pub fn trace_world(
        &self,
        world: &crate::UWorld,
        start: FVector,
        end: FVector,
        channel: i32,
        complex: bool,
        accept: impl Fn(i32) -> bool,
    ) -> Result<Option<FScriptTraceHit>, String> {
        let name = self
            .profiles
            .and_then(|p| p.trace_channel(channel))
            .ok_or_else(|| format!("Unknown trace channel {channel}"))?;
        let sphere = self.line_trace_filtered(start, end, name, &accept);
        let Some(ray) = crate::scene_query::FPhysicsRay::segment(start, end, name, complex) else {
            return Ok(sphere);
        };
        let mesh = world.line_trace_single_by_channel(&ray, accept);
        if let Some(hit) = mesh
            && sphere.is_none_or(|other| hit.result.time < other.result.time)
        {
            return Ok(Some(FScriptTraceHit {
                actor: hit.actor,
                component: hit.component,
                initial_overlap: false,
                item: hit.item,
                face: hit.face,
                result: hit.result,
            }));
        }
        Ok(sphere)
    }

    /// Pick the closest blocking primitive among the linked script components.
    pub fn line_trace_single(
        &self,
        start: FVector,
        end: FVector,
        channel: &str,
    ) -> Option<FScriptTraceHit> {
        self.line_trace_filtered(start, end, channel, |_| true)
    }

    /// Exclude ignored actors before selecting the nearest blocking hit.
    pub fn line_trace_filtered(
        &self,
        start: FVector,
        end: FVector,
        channel: &str,
        accept: impl Fn(i32) -> bool,
    ) -> Option<FScriptTraceHit> {
        self.spheres
            .values()
            .filter(|sphere| {
                self.component_alive(sphere.actor, sphere.component)
                    && accept(sphere.actor)
                    && sphere.response(channel) == ECollisionResponse::Block
            })
            .filter_map(|sphere| {
                let (result, initial_overlap) = sphere.trace(start, end)?;
                Some(FScriptTraceHit {
                    actor: sphere.actor,
                    component: sphere.component,
                    result,
                    initial_overlap,
                    item: -1,
                    face: -1,
                })
            })
            .min_by(|a, b| a.result.time.total_cmp(&b.result.time))
    }

    /// Resolve the interface against the most-derived generated class.
    pub fn implements(&self, id: i32, event: &str) -> bool {
        self.actors
            .get(&id)
            .and_then(|a| self.classes.get(&a.data.class))
            .is_some_and(|layers| layers.iter().any(|class| class.implements(event)))
    }

    /// Route a hit to its actor only while the original primitive remains bound.
    pub fn dispatch_hit(&mut self, hit: FScriptTraceHit, event: &str) -> Result<Value, String> {
        let mesh = self.actors.get(&hit.actor).is_some_and(|actor| {
            actor.data.scene.slot == hit.result.actor
                && actor.data.scene.world(hit.component).is_some()
        });
        if !mesh
            && self
                .spheres
                .get(&hit.component)
                .is_none_or(|s| s.actor != hit.actor || s.owner != hit.result.actor)
        {
            return Err(format!("Invalid hit {}.{}", hit.actor, hit.component));
        }
        self.process_event(hit.actor, event, &[hit.value()])
            .map_err(|e| format!("Hit event {event}: {e}"))
    }
}

#[derive(Default)]
pub struct FScriptInteraction {
    hover: Option<FScriptTraceHit>,
    capture: Option<i32>,
    prompt: String,
}

impl FScriptInteraction {
    /// Refresh the hovered interface and retrieve its Blueprint-authored text output.
    pub fn update(
        &mut self,
        runtime: &mut FLevelScriptRuntime<'_>,
        start: FVector,
        end: FVector,
        channel: &str,
    ) -> Result<&str, String> {
        let next = runtime.line_trace_single(start, end, channel);
        self.update_hit(runtime, next)
            .map_err(|e| format!("Sphere interaction: {e}"))
    }

    /// Route the closest physics hit, including placed mesh components, into the same hover state.
    pub fn update_hit(
        &mut self,
        runtime: &mut FLevelScriptRuntime<'_>,
        next: Option<FScriptTraceHit>,
    ) -> Result<&str, String> {
        if let Some(previous) = self.hover
            && next.is_none_or(|hit| hit.actor != previous.actor)
            && runtime.implements(previous.actor, "OnPlayerStopHover")
        {
            runtime
                .process_event(previous.actor, "OnPlayerStopHover", &[])
                .map_err(|e| format!("Leave hover: {e}"))?;
        }
        self.prompt.clear();
        self.hover = next;
        if let Some(hit) = next
            && runtime.implements(hit.actor, "OnPlayerHover")
        {
            let mut args = [hit.value(), Value::Void];
            runtime
                .process_event_mut(hit.actor, "OnPlayerHover", &mut args)
                .map_err(|e| format!("Hover query: {e}"))?;
            let [_, Value::String(prompt)] = args else {
                return Err("Missing hover text output".into());
            };
            self.prompt = prompt;
        }
        Ok(&self.prompt)
    }

    /// Send one press per input edge and retain the recipient across pointer movement.
    pub fn press(&mut self, runtime: &mut FLevelScriptRuntime<'_>) -> Result<bool, String> {
        if self.capture.is_some() {
            return Ok(false);
        }
        let Some(hit) = self.hover else {
            return Ok(false);
        };
        if !runtime.implements(hit.actor, "OnPlayerInteract") {
            return Ok(false);
        }
        runtime
            .dispatch_hit(hit, "OnPlayerInteract")
            .map_err(|e| format!("Interact press: {e}"))?;
        self.capture = Some(hit.actor);
        Ok(true)
    }

    /// Release the original pressed actor even if it is no longer under the pointer.
    pub fn release(&mut self, runtime: &mut FLevelScriptRuntime<'_>) -> Result<bool, String> {
        let Some(actor) = self.capture.take() else {
            return Ok(false);
        };
        if runtime.implements(actor, "OnPlayerInteractRelease") {
            runtime
                .process_event(actor, "OnPlayerInteractRelease", &[])
                .map_err(|e| format!("Interact release: {e}"))?;
        }
        Ok(true)
    }
}
