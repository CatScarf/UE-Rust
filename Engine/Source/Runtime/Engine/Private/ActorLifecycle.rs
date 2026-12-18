use super::{FLevelScriptBindings, FLevelScriptRuntime};
use core_uobject::frame::{FGeneratedClassData, Value};

impl FLevelScriptBindings {
    /// Detect generated lifecycle handlers without linking construction-only classes.
    pub(super) fn has_lifecycle(layers: &[FGeneratedClassData]) -> bool {
        layers.iter().any(|layer| {
            layer.package.exports.iter().any(|item| {
                item.outer == layer.owner
                    && matches!(item.name.as_str(), "ReceiveBeginPlay" | "ReceiveTick")
                    && layer.package.object(item.class) == Ok("Function")
            })
        })
    }
}

impl FLevelScriptRuntime<'_> {
    /// Execute UserConstructionScript for a single linked actor with optional world geometry context.
    pub fn construct_world(
        &mut self,
        world: Option<&crate::UWorld>,
        id: i32,
    ) -> Result<(), String> {
        let class_id = self
            .actors
            .get(&id)
            .ok_or_else(|| format!("Missing construct actor {id}"))?
            .data
            .class;
        if self.classes.get(&class_id).is_some_and(|layers| {
            layers
                .iter()
                .any(|c| c.implements("UserConstructionScript"))
        }) {
            self.process_world_event(world, id, "UserConstructionScript", &mut [])
                .map_err(|e| format!("Construct {id}: {e}"))?;
        }
        Ok(())
    }

    /// Dispatch startup events only after every placed object and its component references are bound.
    pub fn begin_play(&mut self) -> Result<(), String> {
        self.refresh_overlaps(false)
            .map_err(|e| format!("Initial shape contacts: {e}"))?;
        let ids: Vec<_> = self
            .actors
            .iter()
            .filter_map(|(&id, actor)| (!actor.begun && !actor.destroyed).then_some(id))
            .collect();
        for id in ids {
            let actor = self.actors.get_mut(&id).ok_or("Lost startup actor")?;
            actor.begun = true;
            if actor.data.class > 0 || actor.data.input.auto_receive {
                self.input.set_enabled(id, actor.data.input.priority, true);
            }
            if self.classes[&actor.data.class]
                .iter()
                .any(|c| c.implements("ReceiveBeginPlay"))
            {
                self.process_event(id, "ReceiveBeginPlay", &[])
                    .map_err(|e| format!("Actor {id} BeginPlay: {e}"))?;
            }
        }
        Ok(())
    }

    /// Check actor lifetime and component removal before routing overlaps or traces.
    pub fn component_alive(&self, id: i32, component: i32) -> bool {
        self.actors
            .get(&id)
            .is_some_and(|actor| !actor.destroyed && !actor.removed.contains(&component))
    }

    /// Count outstanding links without exposing mutable callback storage.
    pub fn pending_latent_actions(&self, id: i32) -> Option<usize> {
        self.actors.get(&id).map(|a| a.latent.pending_count())
    }

    /// Advance each ticking actor's actions after ReceiveTick, then process unticked objects once.
    pub(super) fn tick_actors(&mut self, seconds: f32) -> Result<(), String> {
        self.frame = self.frame.checked_add(1).ok_or("World frame overflow")?;
        for i in 0..self.ticks.len() {
            let actor = self.ticks[i];
            if self.actors[&actor].destroyed || !self.actors[&actor].data.tick.enabled {
                continue;
            }
            self.process_event(actor, "ReceiveTick", &[Value::Float(seconds)])
                .map_err(|e| format!("Actor {actor} tick: {e}"))?;
            self.resume(actor, seconds)
                .map_err(|e| format!("Actor {actor} actions: {e}"))?;
        }
        let pending: Vec<_> = self
            .actors
            .iter()
            .filter_map(|(&id, actor)| (actor.latent.pending_count() != 0).then_some(id))
            .collect();
        for actor in pending {
            self.resume(actor, seconds)
                .map_err(|e| format!("World action on actor {actor}: {e}"))?;
        }
        Ok(())
    }

    /// Drain completions before invoking code that may reuse an action UUID.
    fn resume(&mut self, id: i32, seconds: f32) -> Result<(), String> {
        let actor = self.actors.get_mut(&id).ok_or("Lost latent action owner")?;
        let ready = actor
            .latent
            .process_latent_actions(self.frame, seconds)
            .map_err(|e| format!("Advance latent actions: {e}"))?;
        for info in ready {
            self.process_event(id, &info.execution_function, &[Value::Int(info.linkage)])
                .map_err(|e| {
                    format!(
                        "Resume {} at {}: {e}",
                        info.execution_function, info.linkage
                    )
                })?;
        }
        Ok(())
    }
}
