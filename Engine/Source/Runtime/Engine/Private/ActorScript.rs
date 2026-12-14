use super::FScriptActor;
use crate::local_light::ULocalLightComponent;
use core_uobject::frame::{FScriptClass, ScriptObject, Value};
use std::collections::BTreeMap;

pub(super) struct FActorReceiver<'a, 'b> {
    pub id: i32,
    pub actors: &'a mut BTreeMap<i32, FScriptActor>,
    pub classes: &'a BTreeMap<i32, FScriptClass<'b>>,
    pub lights: &'a BTreeMap<i32, usize>,
    pub components: &'a mut [ULocalLightComponent],
    pub materials: &'a BTreeMap<i32, String>,
    pub parameters: &'a mut BTreeMap<i32, BTreeMap<String, Value>>,
    pub stack: Vec<i32>,
}

impl FActorReceiver<'_, '_> {
    /// Switch the receiver for a cross-package call and restore it on both exits.
    pub(super) fn dispatch(
        &mut self,
        id: i32,
        name: &str,
        args: &[Value],
    ) -> Result<Value, String> {
        if self.stack.len() >= 48 || self.stack.contains(&id) {
            return Err(format!("Reentrant actor event {id}.{name}"));
        }
        let actor = self
            .actors
            .get_mut(&id)
            .ok_or_else(|| format!("Unbound actor {id}"))?;
        let class = self
            .classes
            .get(&actor.data.class)
            .ok_or("Missing actor class")?;
        let mut persistent = std::mem::take(&mut actor.frame);
        let previous = std::mem::replace(&mut self.id, id);
        self.stack.push(id);
        let result = class.process_event(name, args, self, &mut persistent);
        self.stack.pop();
        self.id = previous;
        self.actors
            .get_mut(&id)
            .ok_or("Actor disappeared during dispatch")?
            .frame = persistent;
        result.map_err(|e| format!("Actor {id}.{name}: {e}"))
    }

    /// Require a complete finite FLinearColor before writing a native field.
    fn color(value: &Value) -> Result<[f32; 4], String> {
        if let Value::Struct(kind, channels) = value
            && kind == "LinearColor"
            && let [
                Value::Float(r),
                Value::Float(g),
                Value::Float(b),
                Value::Float(a),
            ] = channels.as_slice()
            && [r, g, b, a].iter().all(|v| v.is_finite())
        {
            return Ok([*r, *g, *b, *a]);
        }
        Err(format!("Expected LinearColor, got {value:?}"))
    }

    /// Route light changes directly to the local component consumed by scene extraction.
    fn light(
        light: &mut ULocalLightComponent,
        name: &str,
        args: &[Value],
    ) -> Result<Value, String> {
        match (name, args) {
            ("SetIntensity", [Value::Float(value)]) if value.is_finite() => {
                light.intensity = *value
            }
            ("SetLightColor", [value] | [value, Value::Bool(_)]) => {
                let [r, g, b, _] = Self::color(value).map_err(|e| format!("Light color: {e}"))?;
                light.color = [r, g, b];
            }
            ("SetAttenuationRadius", [Value::Float(radius)])
                if radius.is_finite() && *radius >= 0. =>
            {
                light.attenuation_radius = *radius
            }
            (
                "SetVisibility",
                [Value::Bool(visible)] | [Value::Bool(visible), Value::Bool(false)],
            ) => light.visible = *visible,
            ("IsVisible", []) => return Ok(Value::Bool(light.visible)),
            ("GetLightColor", []) => {
                let [r, g, b] = light.color;
                return Ok(Value::Struct(
                    "LinearColor".into(),
                    vec![
                        Value::Float(r),
                        Value::Float(g),
                        Value::Float(b),
                        Value::Float(1.),
                    ],
                ));
            }
            _ => return Err(format!("Unsupported light method {name} {args:?}")),
        }
        Ok(Value::Void)
    }

    /// Keep material overrides private to the target MID, even with a shared parent.
    fn material(&mut self, id: i32, name: &str, args: &[Value]) -> Result<Value, String> {
        let [Value::Name(parameter), value] = args else {
            return Err(format!("Invalid {name} arguments"));
        };
        match (name, value) {
            ("SetVectorParameterValue", _) => {
                Self::color(value).map_err(|e| format!("Vector {parameter}: {e}"))?;
            }
            ("SetScalarParameterValue", Value::Float(x)) if x.is_finite() => {}
            _ => return Err(format!("Unsupported material call {name} {parameter}")),
        }
        self.parameters
            .entry(id)
            .or_default()
            .insert(parameter.clone(), value.clone());
        Ok(Value::Void)
    }
}

impl ScriptObject for FActorReceiver<'_, '_> {
    const OUTPUTS: &'static [(&'static str, &'static [usize])] = &[("BreakColor", &[1, 2, 3, 4])];

    /// Resolve instance overrides against the current placed object.
    fn property(&self, name: &str) -> Result<Value, String> {
        self.actors
            .get(&self.id)
            .and_then(|a| a.data.fields.get(name))
            .cloned()
            .ok_or_else(|| format!("Unbound property {}.{name}", self.id))
    }

    /// Store a scalar or whole-struct property assignment.
    fn set_property(&mut self, path: &[&str], value: Value) -> Result<(), String> {
        let [name] = path else {
            return Err(format!("Unsupported actor field {path:?}"));
        };
        self.actors
            .get_mut(&self.id)
            .ok_or("Missing current actor")?
            .data
            .fields
            .insert((*name).into(), value);
        Ok(())
    }

    /// Bind native math calls, including reflected output parameters.
    fn invoke(&mut self, name: &str, args: &mut [Value]) -> Result<Value, String> {
        match (name, args) {
            ("MakeColor", values) if values.len() == 4 => {
                let color = Value::Struct("LinearColor".into(), values.to_vec());
                Self::color(&color).map_err(|e| format!("MakeColor: {e}"))?;
                Ok(color)
            }
            ("BreakColor", [color, outputs @ ..]) if outputs.len() == 4 => {
                let channels = Self::color(color).map_err(|e| format!("BreakColor: {e}"))?;
                for (output, value) in outputs.iter_mut().zip(channels) {
                    *output = Value::Float(value)
                }
                Ok(Value::Void)
            }
            ("Multiply_FloatFloat", [Value::Float(a), Value::Float(b)]) => {
                Ok(Value::Float(*a * *b))
            }
            (method, values) => Err(format!("Unbound native {method} {values:?}")),
        }
    }

    /// Dispatch contexts through actor, timeline, light and material object identities.
    fn invoke_on(
        &mut self,
        target: &Value,
        name: &str,
        args: &mut [Value],
    ) -> Result<Value, String> {
        let Value::Object(id) = *target else {
            return Err(format!("Unknown {name} target {target:?}"));
        };
        if self.actors.contains_key(&id) {
            return self
                .dispatch(id, name, args)
                .map_err(|e| format!("Call actor: {e}"));
        }
        if let Some(timeline) = self
            .actors
            .get_mut(&self.id)
            .and_then(|actor| actor.data.timelines.get_mut(&id))
        {
            return timeline
                .invoke(name, args)
                .map_err(|e| format!("Timeline {id}: {e}"));
        }
        if let Some(&index) = self.lights.get(&id) {
            let light = self
                .components
                .get_mut(index)
                .ok_or("Stale light component")?;
            return Self::light(light, name, args).map_err(|e| format!("Light {id}: {e}"));
        }
        if self.materials.contains_key(&id) {
            return self
                .material(id, name, args)
                .map_err(|e| format!("Material {id}: {e}"));
        }
        Err(format!("Unbound object {id} for {name}"))
    }
}
