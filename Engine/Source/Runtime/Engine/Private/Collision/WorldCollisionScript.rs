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
}

impl FScriptTraceHit {
    /// Marshal the native hit into the reflected interface parameter.
    pub fn value(self) -> Value {
        self.result
            .placed(self.actor, self.component, self.initial_overlap)
    }
}

impl FLevelScriptRuntime<'_> {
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
                accept(sphere.actor) && sphere.response(channel) == ECollisionResponse::Block
            })
            .filter_map(|sphere| {
                let (result, initial_overlap) = sphere.trace(start, end)?;
                Some(FScriptTraceHit {
                    actor: sphere.actor,
                    component: sphere.component,
                    result,
                    initial_overlap,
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
        if self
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
