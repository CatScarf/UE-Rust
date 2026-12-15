use core_uobject::{frame, package::FPackage};
use frame::{ScriptObject, Value};
use std::{collections::BTreeMap, path::Path};

pub struct UInputModifierBlueprint {
    data: frame::FGeneratedClassData,
    persistent: frame::FPersistentUberGraphFrame,
    receiver: FModifierReceiver,
}

impl std::fmt::Debug for UInputModifierBlueprint {
    /// Keep diagnostics independent of the size of the loaded package.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("InputModifier")
            .field(&self.data.package_name)
            .finish()
    }
}

struct FModifierReceiver {
    fields: BTreeMap<String, Value>,
    dimensions: usize,
}

impl UInputModifierBlueprint {
    /// Link the generated modifier referenced by a mapping subobject.
    pub(super) fn load(content: &Path, outer: &FPackage, name: &str) -> Result<Self, String> {
        let class = outer
            .exports
            .iter()
            .find(|e| outer.object(e.class) == Ok(name))
            .ok_or("No matching modifier export")?
            .class;
        let path = outer
            .imported_package(class)
            .map_err(|e| format!("Modifier import: {e}"))?
            .ok_or("Missing modifier import")?;
        let file = ue_core::paths::FPaths::game_asset(content, path)
            .map_err(|e| format!("Modifier path: {e}"))?;
        let bytes = std::fs::read(&file).map_err(|e| format!("Read {}: {e}", file.display()))?;
        let package = FPackage::read(&bytes).map_err(|e| format!("Modifier package: {e}"))?;
        let owner = package
            .exports
            .iter()
            .position(|e| e.name == name && e.outer == 0)
            .ok_or("Missing generated modifier class")? as i32
            + 1;
        let fields = package
            .class_defaults(&bytes, owner)
            .map_err(|e| format!("Modifier defaults: {e}"))?;
        Ok(Self {
            data: frame::FGeneratedClassData {
                bytes,
                package,
                owner,
                package_name: path.into(),
            },
            persistent: Default::default(),
            receiver: FModifierReceiver {
                fields,
                dimensions: 0,
            },
        })
    }

    /// Execute the authored ModifyRaw function and preserve instance fields across frames.
    pub(super) fn evaluate(
        &mut self,
        value: [f64; 3],
        dimensions: usize,
        dt: f32,
    ) -> Result<[f64; 3], String> {
        self.receiver.dimensions = dimensions;
        let class =
            frame::FScriptClass::load(&self.data.package, &self.data.bytes, self.data.owner)
                .map_err(|e| format!("Link modifier: {e}"))?;
        let args = [
            Value::ExternalObject("EnhancedPlayerInput".into(), "PlayerInput".into()),
            Value::InputAction(value),
            Value::Float(dt),
        ];
        let result = class
            .process_event("ModifyRaw", &args, &mut self.receiver, &mut self.persistent)
            .map_err(|e| format!("Execute {}: {e}", self.data.package_name))?;
        match result {
            Value::InputAction(v) if v.iter().all(|x| x.is_finite()) => Ok(v),
            _ => Err(format!("Invalid modifier output {result:?}")),
        }
    }
}

impl ScriptObject for FModifierReceiver {
    const OUTPUTS: &'static [(&'static str, &'static [usize])] =
        &[("BreakInputActionValue", &[1, 2, 3, 4])];

    /// Update streams passed by reference in the modifier frame.
    fn reference_slots(&self, name: &str) -> &'static [usize] {
        if name == "RandomFloatFromStream" {
            &[0]
        } else {
            &[]
        }
    }

    /// Read a field initialized from the modifier class defaults.
    fn property(&self, name: &str) -> Result<Value, String> {
        self.fields
            .get(name)
            .cloned()
            .ok_or_else(|| format!("Unknown modifier field {name}"))
    }

    /// Retain mutable modifier properties independently for each key.
    fn set_property(&mut self, path: &[&str], value: Value) -> Result<(), String> {
        let [field] = path else {
            return Err(format!("Invalid modifier property {path:?}"));
        };
        self.fields.insert((*field).into(), value);
        Ok(())
    }

    /// Route action-value pins and native parent calls from generated modifier functions.
    fn invoke(&mut self, name: &str, args: &mut [Value]) -> Result<Value, String> {
        match (name, &mut *args) {
            ("ModifyRaw", [_, Value::InputAction(value), _]) => Ok(Value::InputAction(*value)),
            ("BreakInputActionValue", [Value::InputAction([a, b, c]), x, y, z, kind]) => {
                *x = Value::Double(*a);
                *y = Value::Double(*b);
                *z = Value::Double(*c);
                *kind = Value::Int(self.dimensions as i32);
                Ok(Value::Void)
            }
            (
                "MakeInputActionValueOfType",
                [
                    Value::Double(x),
                    Value::Double(y),
                    Value::Double(z),
                    Value::Int(kind),
                ],
            ) if (0..=3).contains(kind) => {
                let mut result = [*x, *y, *z];
                result[(*kind as usize).max(1)..].fill(0.);
                Ok(Value::InputAction(result))
            }
            _ => ue_engine::kismet_math::UKismetMathLibrary::invoke(name, args)
                .ok_or_else(|| format!("Unknown modifier call {name} {args:?}")),
        }
    }
}
