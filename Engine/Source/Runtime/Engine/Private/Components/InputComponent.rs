use crate::{
    input_delegate_binding::{FBlueprintInputDelegateBinding, FInputBinding},
    player_input::UPlayerInput,
};
use core_uobject::frame::{
    FGeneratedClassData, FPersistentUberGraphFrame, FScriptClass, ScriptObject, Value,
};

struct FInputLayer<'a> {
    class: FScriptClass<'a>,
    frame: FPersistentUberGraphFrame,
}

pub struct UInputComponent<'a> {
    layers: Vec<FInputLayer<'a>>,
    delegates: Vec<(usize, FBlueprintInputDelegateBinding)>,
}

impl<'a> UInputComponent<'a> {
    /// Apply generated input bindings in class order before binding sibling delegates.
    pub fn bind(classes: &'a [FGeneratedClassData]) -> Result<Self, String> {
        let mut component = Self {
            layers: Vec::new(),
            delegates: Vec::new(),
        };
        for data in classes {
            let incoming = FBlueprintInputDelegateBinding::load(data)
                .map_err(|e| format!("Input {}: {e}", data.package_name))?;
            let class = FScriptClass::load(&data.package, &data.bytes, data.owner)
                .map_err(|e| format!("Input class {}: {e}", data.package_name))?;
            for delegate in &incoming {
                if delegate.function != "None" && !class.implements(&delegate.function) {
                    return Err(format!("Unknown input function {}", delegate.function));
                }
                if delegate.override_parent {
                    component.delegates.retain(|(_, previous)| {
                        previous.input != delegate.input || previous.function == "None"
                    });
                }
            }
            let index = component.layers.len();
            for delegate in incoming {
                if delegate.function == "None"
                    && component
                        .delegates
                        .iter()
                        .any(|(_, item)| item.input == delegate.input && item.function == "None")
                {
                    continue;
                }
                component.delegates.push((index, delegate));
            }
            component.layers.push(FInputLayer {
                class,
                frame: Default::default(),
            });
        }
        Ok(component)
    }

    /// Test the inherited event table before invoking an optional receiver.
    pub fn implements(&self, name: &str) -> bool {
        self.layers.iter().any(|layer| layer.class.implements(name))
    }

    /// Return the number of active generated bindings after parent overrides.
    pub fn binding_count(&self) -> usize {
        self.delegates.len()
    }

    /// Dispatch ordinary actor events through the same persistent frames as input callbacks.
    pub fn event(
        &mut self,
        name: &str,
        args: &[Value],
        host: &mut impl ScriptObject,
    ) -> Result<Value, String> {
        let layer = self
            .layers
            .iter_mut()
            .rev()
            .find(|layer| layer.class.implements(name))
            .ok_or_else(|| format!("Missing player function {name}"))?;
        layer
            .class
            .process_event(name, args, host, &mut layer.frame)
            .map_err(|e| format!("Player event {name}: {e}"))
    }

    /// Invoke exact key edges before the per-frame axis delegates.
    pub fn dispatch(
        &mut self,
        input: &mut UPlayerInput,
        paused: bool,
        host: &mut impl ScriptObject,
    ) -> Result<usize, String> {
        let mut calls = 0;
        for (chord, edge) in input.take_events() {
            let mut matched = Vec::new();
            let mut best = 0;
            for (layer, delegate) in &self.delegates {
                if delegate.function == "None" || paused && !delegate.paused {
                    continue;
                }
                let rank = match &delegate.input {
                    FInputBinding::Key(key, event) if *event == edge && key.matches(&chord) => {
                        Some(key.specificity())
                    }
                    FInputBinding::Action(action, event) if *event == edge => {
                        input.settings.actions.get(action).and_then(|items| {
                            items
                                .iter()
                                .filter(|key| key.matches(&chord))
                                .map(|key| key.specificity())
                                .max()
                        })
                    }
                    _ => None,
                };
                let Some(rank) = rank else { continue };
                if rank > best {
                    matched.clear();
                    best = rank
                }
                if rank == best {
                    matched.push((*layer, delegate))
                }
            }
            for (index, delegate) in matched {
                let layer = &mut self.layers[index];
                let key = Value::Struct("Key".into(), vec![Value::Name(chord.key.clone())]);
                layer
                    .class
                    .process_event(&delegate.function, &[key], host, &mut layer.frame)
                    .map_err(|e| format!("Key {} {edge:?}: {e}", chord.key))?;
                calls += 1;
            }
        }
        for (index, delegate) in &self.delegates {
            let FInputBinding::Axis(axis) = &delegate.input else {
                continue;
            };
            if delegate.function == "None" || paused && !delegate.paused {
                continue;
            }
            let layer = &mut self.layers[*index];
            layer
                .class
                .process_event(
                    &delegate.function,
                    &[Value::Float(input.axis(axis))],
                    host,
                    &mut layer.frame,
                )
                .map_err(|e| format!("Axis {axis}: {e}"))?;
            calls += 1;
        }
        Ok(calls)
    }
}
