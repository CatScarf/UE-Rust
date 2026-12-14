use crate::{ETriggerEvent, FInputActionInstance, UEnhancedInputLibrary};
use core_uobject::{
    frame::{FScriptClass, ScriptObject, Value},
    package::FPackage,
    property::FPropertyTag,
};
use ue_core::archive::FArchive;

#[derive(Debug)]
pub struct FBlueprintEnhancedInputActionBinding {
    pub input_action: i32,
    pub action_name: String,
    pub trigger_event: ETriggerEvent,
    pub function_name_to_bind: String,
}

pub struct UEnhancedInputActionDelegateBinding {
    pub owner: i32,
    pub bindings: Vec<FBlueprintEnhancedInputActionBinding>,
}

/// Resolve a serialized field name or an enum value with its optional namespace.
pub(crate) fn name(package: &FPackage, tag: &FPropertyTag<'_>) -> Result<String, String> {
    if tag.data.len() != 8 {
        return Err(format!("Invalid name size for {}", tag.name));
    }
    package
        .names
        .resolve(&mut FArchive::new(tag.data))
        .map_err(|e| format!("Read {}: {e}", tag.name))
}

impl UEnhancedInputActionDelegateBinding {
    /// Discover generated input delegates under their Blueprint class exports.
    pub fn load(bytes: &[u8], package: &FPackage) -> Result<Vec<Self>, String> {
        let mut result = Vec::new();
        for export in &package.exports {
            if package
                .object(export.class)
                .map_err(|e| format!("Class of {}: {e}", export.name))?
                != "EnhancedInputActionDelegateBinding"
            {
                continue;
            }
            let tags = FPropertyTag::read(bytes, package, export)
                .map_err(|e| format!("Delegate export {}: {e}", export.name))?;
            let mut bindings = Vec::new();
            for tag in tags
                .iter()
                .filter(|t| t.name == "InputActionDelegateBindings")
            {
                let rows = tag
                    .structures(
                        &package.names,
                        package.summary.ue5,
                        "BlueprintEnhancedInputActionBinding",
                    )
                    .map_err(|e| format!("Binding array: {e}"))?;
                for (i, row) in rows.iter().enumerate() {
                    let field = |key: &str| {
                        row.iter()
                            .find(|t| t.name == key)
                            .ok_or_else(|| format!("Binding {i} missing {key}"))
                    };
                    let input_action = field("InputAction")
                        .map_err(|e| format!("Action: {e}"))?
                        .object_index()
                        .map_err(|e| format!("Action {i}: {e}"))?;
                    let action_name = package
                        .object(input_action)
                        .map_err(|e| format!("Resolve action {i}: {e}"))?
                        .to_owned();
                    let function_name_to_bind = name(
                        package,
                        field("FunctionNameToBind").map_err(|e| format!("Callback: {e}"))?,
                    )
                    .map_err(|e| format!("Function {i}: {e}"))?;
                    let trigger_event =
                        if let Some(tag) = row.iter().find(|t| t.name == "TriggerEvent") {
                            name(package, tag)
                                .map_err(|e| format!("Trigger {i}: {e}"))?
                                .parse()
                                .map_err(|e| format!("Trigger type {i}: {e}"))?
                        } else {
                            ETriggerEvent::None
                        };
                    bindings.push(FBlueprintEnhancedInputActionBinding {
                        input_action,
                        action_name,
                        trigger_event,
                        function_name_to_bind,
                    });
                }
            }
            result.push(Self {
                owner: export.outer,
                bindings,
            });
        }
        Ok(result)
    }

    /// Bind the script class once and keep a persistent graph frame for this input component.
    pub fn bind<'a>(
        &'a self,
        bytes: &'a [u8],
        package: &'a FPackage,
    ) -> Result<UEnhancedInputComponent<'a>, String> {
        let class = FScriptClass::load(package, bytes, self.owner)
            .map_err(|e| format!("Input class {}: {e}", self.owner))?;
        Ok(UEnhancedInputComponent {
            class,
            delegates: &self.bindings,
            frame: Default::default(),
        })
    }
}

pub struct UEnhancedInputComponent<'a> {
    class: FScriptClass<'a>,
    delegates: &'a [FBlueprintEnhancedInputActionBinding],
    frame: ue_engine::latent::FLatentScriptFrame,
}

impl UEnhancedInputComponent<'_> {
    /// Resume deferred pawn events even on frames without input.
    pub fn tick_latent(
        &mut self,
        receiver: &mut impl ScriptObject,
        delta: f32,
    ) -> Result<usize, String> {
        self.frame
            .tick(&self.class, &mut UEnhancedInputLibrary(receiver), delta)
            .map_err(|e| format!("Pawn continuation: {e}"))
    }

    /// Invoke matching dynamic delegates in serialized order with the original source action.
    pub fn dispatch(
        &mut self,
        receiver: &mut impl ScriptObject,
        action: &str,
        instance: FInputActionInstance,
    ) -> Result<usize, String> {
        dispatch_bindings(
            self.delegates,
            &self.class,
            &mut self.frame,
            receiver,
            action,
            instance,
        )
        .map_err(|e| format!("Pawn input: {e}"))
    }
}

/// Invoke a controller or pawn's delegates on the same persistent frame as its other events.
pub(crate) fn dispatch_bindings(
    delegates: &[FBlueprintEnhancedInputActionBinding],
    class: &FScriptClass<'_>,
    frame: &mut ue_engine::latent::FLatentScriptFrame,
    receiver: &mut impl ScriptObject,
    action: &str,
    instance: FInputActionInstance,
) -> Result<usize, String> {
    let mut count = 0;
    for delegate in delegates {
        if !delegate.action_name.eq_ignore_ascii_case(action)
            || delegate.trigger_event != instance.event
        {
            continue;
        }
        let args = [
            Value::InputAction(instance.value),
            Value::Float(instance.elapsed),
            Value::Float(instance.triggered),
            Value::Object(delegate.input_action),
        ];
        frame
            .process_event(
                class,
                &delegate.function_name_to_bind,
                &args,
                &mut UEnhancedInputLibrary(receiver),
            )
            .map_err(|e| {
                format!(
                    "Dispatch {action} to {}: {e}",
                    delegate.function_name_to_bind
                )
            })?;
        count += 1;
    }
    Ok(count)
}
