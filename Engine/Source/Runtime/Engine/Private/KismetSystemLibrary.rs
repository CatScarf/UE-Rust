use super::{FDelayAction, FLatentActionInfo, FLatentActionManager};
use core_uobject::frame::{ScriptObject, Value};

pub(super) struct UKismetSystemLibrary<'a, T> {
    pub object: &'a mut T,
    pub manager: &'a mut FLatentActionManager,
}

impl<T: ScriptObject> ScriptObject for UKismetSystemLibrary<'_, T> {
    const OUTPUTS: &'static [(&'static str, &'static [usize])] = T::OUTPUTS;

    /// Retain dynamic output metadata from the original receiver.
    fn output_slots(&self, name: &str) -> &'static [usize] {
        let pins = self.object.output_slots(name);
        if !pins.is_empty() {
            return pins;
        }
        crate::kismet_math::UKismetMathLibrary::OUTPUTS
            .iter()
            .find_map(|(method, slots)| (*method == name).then_some(*slots))
            .unwrap_or_default()
    }

    /// Preserve references passed through the system library.
    fn reference_slots(&self, name: &str) -> &'static [usize] {
        let pins = self.object.reference_slots(name);
        if !pins.is_empty() {
            return pins;
        }
        crate::kismet_math::UKismetMathLibrary::references(name)
    }

    /// Resolve fields in the calling Blueprint.
    fn set_property(&mut self, path: &[&str], value: Value) -> Result<(), String> {
        self.object
            .set_property(path, value)
            .map_err(|e| format!("Update {path:?}: {e}"))
    }

    /// Read the active receiver's field.
    fn property(&self, name: &str) -> Result<Value, String> {
        self.object
            .property(name)
            .map_err(|e| format!("Graph property {name}: {e}"))
    }

    /// Preserve explicit object contexts for subsystem and interface calls.
    fn invoke_on(
        &mut self,
        target: &Value,
        name: &str,
        args: &mut [Value],
    ) -> Result<Value, String> {
        if *target == Value::SelfObject {
            return self
                .invoke(name, args)
                .map_err(|e| format!("Graph self {name}: {e}"));
        }
        self.object
            .invoke_on(target, name, args)
            .map_err(|e| format!("Graph context {name}: {e}"))
    }

    /// Bind the native delay nodes to this object's simulation clock.
    fn invoke(&mut self, name: &str, args: &mut [Value]) -> Result<Value, String> {
        if let Some(value) = crate::kismet_math::UKismetMathLibrary::invoke(name, args) {
            return Ok(value);
        }
        if name.starts_with("Array_") {
            return crate::kismet_array::UKismetArrayLibrary::invoke(name, args)
                .map_err(|e| format!("Script array {name}: {e}"));
        }
        let (delay, callback) = match (name, &*args) {
            ("IsValid", [Value::Object(id)]) => return Ok(Value::Bool(*id != 0)),
            ("IsValid", [Value::Subsystem(_) | Value::ExternalObject(..) | Value::SelfObject]) => {
                return Ok(Value::Bool(true));
            }
            ("Delay" | "RetriggerableDelay", [Value::SelfObject, Value::Float(duration), info]) => {
                (FDelayAction::Seconds(*duration), info)
            }
            ("DelayUntilNextFrame", [Value::SelfObject, info]) => (FDelayAction::NextFrame, info),
            ("DelayUntilNextTick", [Value::SelfObject, info]) => (FDelayAction::NextTick, info),
            _ => {
                return self
                    .object
                    .invoke(name, args)
                    .map_err(|e| format!("Receiver {name}: {e}"));
            }
        };
        let info =
            FLatentActionInfo::from_value(callback).map_err(|e| format!("Bind {name}: {e}"))?;
        self.manager
            .add_new_action(info, delay, name == "RetriggerableDelay")
            .map_err(|e| format!("Schedule {name}: {e}"))?;
        Ok(Value::Void)
    }
}
