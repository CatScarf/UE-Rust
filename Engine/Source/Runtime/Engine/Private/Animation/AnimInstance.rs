use super::{
    FAnimGraphNode, FAnimInstanceProxy, UAnimBlueprintGeneratedClass,
    access::{ECopyTarget, FExposedValueHandler},
};
use crate::kismet_math::UKismetMathLibrary;
use core_uobject::{
    frame::{FPersistentUberGraphFrame, FScriptClass, ScriptObject, Value},
    package::FPackage,
};
use std::collections::BTreeMap;

#[derive(Default, Clone, Copy)]
pub struct FAnimMovementSnapshot {
    pub velocity: [f64; 3],
    pub acceleration: [f64; 3],
    pub rotation: [f64; 3],
    pub falling: bool,
    pub orient_rotation_to_movement: bool,
}

struct FAnimReceiver {
    input: FAnimMovementSnapshot,
    values: BTreeMap<String, Value>,
    results: BTreeMap<String, bool>,
}

impl FAnimReceiver {
    /// Evaluate signed movement direction against the character's forward and right axes.
    fn direction([x, y, _]: [f64; 3], rotation: [f64; 3]) -> f32 {
        let speed = x.hypot(y);
        if speed * speed <= 1e-8 {
            return 0.;
        }
        let rotation = ue_core::transform::FQuat::from_rotator(rotation);
        let [fx, fy, _] = rotation.rotate([1., 0., 0.]);
        let [rx, ry, _] = rotation.rotate([0., 1., 0.]);
        let angle = ((fx * x + fy * y) / speed)
            .clamp(-1., 1.)
            .acos()
            .to_degrees() as f32;
        if rx * x + ry * y < 0. { -angle } else { angle }
    }
}

impl ScriptObject for FAnimReceiver {
    const OUTPUTS: &'static [(&'static str, &'static [usize])] = UKismetMathLibrary::OUTPUTS;

    /// Read a regular property on the current animation instance.
    fn property(&self, name: &str) -> Result<Value, String> {
        self.values
            .get(name)
            .cloned()
            .ok_or_else(|| format!("Unknown animation field {name}"))
    }

    /// Accept assignments to the instance and transition result struct members.
    fn set_property(&mut self, path: &[&str], value: Value) -> Result<(), String> {
        match (path, value) {
            ([name], value) => {
                self.values.insert((*name).into(), value);
            }
            ([node, "bCanEnterTransition"], Value::Bool(value)) => {
                self.results.insert((*node).into(), value);
            }
            _ => return Err(format!("Unsupported animation assignment {path:?}")),
        }
        Ok(())
    }

    /// Read the owner and movement component through explicit Blueprint object contexts.
    fn property_on(&self, target: &Value, name: &str) -> Result<Value, String> {
        let Value::ExternalObject(class, owner) = target else {
            return Err(format!("Invalid context {target:?}"));
        };
        match (class.as_str(), name) {
            ("Character", "CharacterMovement") => Ok(Value::ExternalObject(
                "CharacterMovementComponent".into(),
                owner.clone(),
            )),
            ("CharacterMovementComponent", "Velocity") => Ok(Value::Vector(self.input.velocity)),
            ("CharacterMovementComponent", "bOrientRotationToMovement") => {
                Ok(Value::Bool(self.input.orient_rotation_to_movement))
            }
            _ => Err(format!("Unsupported context property {class}.{name}")),
        }
    }

    /// Dispatch movement and character methods against the same update snapshot.
    fn invoke_on(
        &mut self,
        target: &Value,
        name: &str,
        args: &mut [Value],
    ) -> Result<Value, String> {
        let Value::ExternalObject(class, _) = target else {
            return Err(format!("Invalid method receiver {target:?}"));
        };
        match (class.as_str(), name, &*args) {
            ("Character", "K2_GetActorRotation", []) => Ok(Value::Rotator(self.input.rotation)),
            ("CharacterMovementComponent", "GetCurrentAcceleration", []) => {
                Ok(Value::Vector(self.input.acceleration))
            }
            ("CharacterMovementComponent", "IsFalling", []) => Ok(Value::Bool(self.input.falling)),
            _ => Err(format!("Unsupported animation method {class}.{name}")),
        }
    }

    /// Resolve native animation and Kismet calls issued by generated functions.
    fn invoke(&mut self, name: &str, args: &mut [Value]) -> Result<Value, String> {
        if let Some(value) = UKismetMathLibrary::invoke(name, args) {
            return Ok(value);
        }
        match (name, &*args) {
            ("GetOwningActor", []) => Ok(Value::ExternalObject("Character".into(), "Owner".into())),
            ("IsValid", [Value::ExternalObject(..) | Value::SelfObject]) => Ok(Value::Bool(true)),
            ("IsValid", [Value::Object(id)]) => Ok(Value::Bool(*id != 0)),
            ("CalculateDirection", [Value::Vector(v), Value::Rotator(rotation)]) => {
                Ok(Value::Float(Self::direction(*v, *rotation)))
            }
            _ => Err(format!("Unknown animation call {name}({args:?})")),
        }
    }
}

pub struct UAnimInstance<'a> {
    class: FScriptClass<'a>,
    handlers: Vec<FExposedValueHandler>,
    receiver: FAnimReceiver,
    frame: FPersistentUberGraphFrame,
    results: Vec<Option<bool>>,
    blend_inputs: Vec<Option<[f64; 2]>>,
    owner: i32,
    package: String,
}

impl<'a> UAnimInstance<'a> {
    /// Link event bytecode and sparse exposed value handlers for a character-owned graph.
    pub fn initialize_character(
        bytes: &'a [u8],
        pkg: &'a FPackage,
        data: &UAnimBlueprintGeneratedClass,
        input: FAnimMovementSnapshot,
    ) -> Result<Self, String> {
        let id = data.owner;
        let class =
            FScriptClass::load(pkg, bytes, id).map_err(|e| format!("Animation scripts: {e}"))?;
        let cdo = pkg
            .exports
            .iter()
            .find(|e| e.class == id && e.name.starts_with("Default__"))
            .ok_or("No animation defaults")?;
        let export = pkg
            .exports
            .get(id as usize - 1)
            .ok_or("No animation class")?;
        let generated = core_uobject::property::FPropertyTag::read(bytes, pkg, export)
            .map_err(|e| format!("Generated properties: {e}"))?;
        let defaults = core_uobject::property::FPropertyTag::read(bytes, pkg, cdo)
            .map_err(|e| format!("Default properties: {e}"))?;
        let tail = bytes
            .get((cdo.offset + cdo.script.end) as usize..(cdo.offset + cdo.size) as usize)
            .ok_or("Missing sparse animation defaults")?;
        let handlers = FExposedValueHandler::read(pkg, &generated, &defaults, tail, data)
            .map_err(|e| format!("Exposed values: {e}"))?;
        let mut receiver = FAnimReceiver {
            input,
            values: BTreeMap::new(),
            results: BTreeMap::new(),
        };
        let mut frame = FPersistentUberGraphFrame::default();
        class
            .process_event(
                "BlueprintInitializeAnimation",
                &[],
                &mut receiver,
                &mut frame,
            )
            .map_err(|e| format!("Initialize animation: {e}"))?;
        let results = vec![None; data.nodes.len()];
        let blend_inputs = data
            .nodes
            .iter()
            .map(|node| match node {
                FAnimGraphNode::Player(asset) => asset.parameters,
                _ => None,
            })
            .collect();
        Ok(Self {
            class,
            handlers,
            receiver,
            frame,
            results,
            blend_inputs,
            owner: id,
            package: pkg.summary.name.clone(),
        })
    }

    /// Expose a computed instance field for graph inspection.
    pub fn property(&self, name: &str) -> Option<&Value> {
        self.receiver.values.get(name)
    }

    /// Return the live input coordinates of a linked BlendSpace node.
    pub fn blend_input(&self, node: usize) -> Option<[f64; 2]> {
        self.blend_inputs.get(node).copied().flatten()
    }

    /// Evaluate the update graph before its exposed-value handlers and transition delegates.
    pub fn update_animation(
        &mut self,
        proxy: &mut FAnimInstanceProxy,
        root: usize,
        input: FAnimMovementSnapshot,
        delta: f64,
    ) -> Result<(), String> {
        if !delta.is_finite() || delta < 0. || delta > f64::from(f32::MAX) {
            return Err("Invalid animation delta".into());
        }
        if self.owner != proxy.class.owner || self.package != proxy.class.package {
            return Err("Animation class mismatch".into());
        }
        self.receiver.input = input;
        self.class
            .process_event(
                "BlueprintUpdateAnimation",
                &[Value::Float(delta as f32)],
                &mut self.receiver,
                &mut self.frame,
            )
            .map_err(|e| format!("Update animation: {e}"))?;
        for handler in &self.handlers {
            if let Some(function) = &handler.function {
                self.class
                    .process_event(function, &[], &mut self.receiver, &mut self.frame)
                    .map_err(|e| format!("Evaluate {function}: {e}"))?;
            }
            let node = handler.node;
            for copy in &handler.copies {
                if copy.active_only && !proxy.relevant(node) {
                    continue;
                }
                let value = self
                    .receiver
                    .property(&copy.source)
                    .map_err(|e| format!("Copy {}: {e}", handler.name))?;
                match (&copy.target, value) {
                    (ECopyTarget::Rule, Value::Bool(v)) => {
                        self.receiver
                            .results
                            .insert(handler.name.clone(), v ^ copy.negate);
                    }
                    (ECopyTarget::Field(key), Value::Bool(v)) => {
                        self.receiver
                            .values
                            .insert(key.clone(), Value::Bool(v ^ copy.negate));
                    }
                    (ECopyTarget::Axis(axis), Value::Double(v)) => {
                        let input = self.blend_inputs[node]
                            .as_mut()
                            .ok_or("Missing player input")?;
                        input[*axis] = f64::from(v as f32);
                    }
                    _ => return Err(format!("Invalid property copy from {}", copy.source)),
                }
            }
            self.results[node] = self.receiver.results.get(&handler.name).copied();
            if let Some(input) = self.blend_inputs[node] {
                proxy
                    .set_blend_input(node, input, !proxy.relevant(node))
                    .map_err(|e| format!("Drive {}: {e}", handler.name))?;
            }
        }
        proxy
            .update(root, delta, |rule| {
                self.results.get(rule).copied().flatten()
            })
            .map_err(|e| format!("Animation state update: {e}"))
    }
}
