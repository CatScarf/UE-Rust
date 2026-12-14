#[path = "../Public/DelayAction.rs"]
mod delay;
pub use delay::{FDelayAction, FLatentActionInfo};
#[path = "KismetSystemLibrary.rs"]
mod system;
use core_uobject::frame::{FPersistentUberGraphFrame, FScriptClass, ScriptObject, Value};

struct FPendingLatentAction {
    info: FLatentActionInfo,
    delay: FDelayAction,
    initial_parity: bool,
}

#[derive(Default)]
pub struct FLatentActionManager {
    pending: Vec<FPendingLatentAction>,
    last_frame: Option<u64>,
}

impl FLatentActionManager {
    /// Register a single callback per object-local UUID and reset only retriggerable timers.
    pub fn add_new_action(
        &mut self,
        info: FLatentActionInfo,
        delay: FDelayAction,
        retrigger: bool,
    ) -> Result<(), String> {
        if matches!(delay,FDelayAction::Seconds(t) if !t.is_finite()) {
            return Err(format!("Invalid delay for {}", info.execution_function));
        }
        if let Some(action) = self.pending.iter_mut().find(|a| a.info.uuid == info.uuid) {
            if retrigger {
                if !matches!(
                    (action.delay, delay),
                    (FDelayAction::Seconds(_), FDelayAction::Seconds(_))
                ) {
                    return Err(format!("Cannot reset frame delay {}", info.uuid));
                }
                action.delay = delay;
            }
            return Ok(());
        }
        let initial_parity = self.last_frame.unwrap_or_default() & 1 != 0;
        self.pending.push(FPendingLatentAction {
            info,
            delay,
            initial_parity,
        });
        Ok(())
    }

    /// Drop outstanding work when the callback target is unbound.
    pub fn remove_actions_for_object(&mut self) {
        self.pending.clear()
    }

    /// Report actions still waiting on a game frame or elapsed time.
    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }

    /// Drain completions before calling script so a continuation may reuse its own UUID.
    pub fn process_latent_actions(
        &mut self,
        frame: u64,
        delta: f32,
    ) -> Result<Vec<FLatentActionInfo>, String> {
        if !delta.is_finite() || delta < 0. {
            return Err(format!("Invalid latent delta {delta}"));
        }
        if self.last_frame == Some(frame) {
            return Ok(Vec::new());
        }
        if self.last_frame.is_some_and(|last| last > frame) {
            return Err(format!("Latent frame moved backward to {frame}"));
        }
        self.last_frame = Some(frame);
        let parity = frame & 1 != 0;
        let ready = self
            .pending
            .extract_if(.., |action| {
                action.delay.update(delta, parity != action.initial_parity)
            })
            .filter_map(|a| (a.info.linkage != -1).then_some(a.info))
            .collect();
        Ok(ready)
    }
}

#[derive(Default)]
pub struct FLatentScriptFrame {
    persistent: FPersistentUberGraphFrame,
    manager: FLatentActionManager,
    frame: u64,
}

impl FLatentScriptFrame {
    /// Invoke an event with the same graph storage used by its continuations.
    pub fn process_event(
        &mut self,
        class: &FScriptClass<'_>,
        method: &str,
        args: &[Value],
        receiver: &mut impl ScriptObject,
    ) -> Result<Value, String> {
        let mut context = system::UKismetSystemLibrary {
            object: receiver,
            manager: &mut self.manager,
        };
        class
            .process_event(method, args, &mut context, &mut self.persistent)
            .map_err(|e| format!("Script event {method}: {e}"))
    }

    /// Resume ready links once, deferring any new delays until the following tick.
    pub fn tick(
        &mut self,
        class: &FScriptClass<'_>,
        receiver: &mut impl ScriptObject,
        delta: f32,
    ) -> Result<usize, String> {
        let next = self.frame.checked_add(1).ok_or("Game frame overflow")?;
        let ready = self
            .manager
            .process_latent_actions(next, delta)
            .map_err(|e| format!("Update latent actions: {e}"))?;
        self.frame = next;
        let count = ready.len();
        for info in ready {
            self.process_event(
                class,
                &info.execution_function,
                &[Value::Int(info.linkage)],
                receiver,
            )
            .map_err(|e| format!("Resume UUID {} at {}: {e}", info.uuid, info.linkage))?;
        }
        Ok(count)
    }

    /// Inspect pending work without consuming the next simulation step.
    pub fn pending_count(&self) -> usize {
        self.manager.pending_count()
    }
}
