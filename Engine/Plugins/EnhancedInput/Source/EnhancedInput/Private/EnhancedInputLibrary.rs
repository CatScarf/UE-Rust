use core_uobject::frame::{ScriptObject, Value};
#[path = "InputMappingContext.rs"]
mod context;
#[path = "EnhancedInputSubsystems.rs"]
mod subsystems;
pub use subsystems::UEnhancedInputLocalPlayerSubsystem;
#[path = "InputModifiers.rs"]
mod modifiers;
#[path = "EnhancedPlayerInput.rs"]
mod player;
pub use context::{FEnhancedActionKeyMapping, UInputAction, UInputMappingContext};
pub use modifiers::{DeadZoneType, UInputModifier};
pub use player::UEnhancedPlayerInput;
#[path = "EnhancedInputActionDelegateBinding.rs"]
mod delegates;
pub use delegates::{
    FBlueprintEnhancedInputActionBinding, UEnhancedInputActionDelegateBinding,
    UEnhancedInputComponent,
};
#[path = "../Public/InputTriggers.rs"]
mod triggers;
pub use triggers::{ETriggerEvent, ETriggerState, FInputActionInstance, UInputTrigger};

pub struct UEnhancedInputLibrary<'a, T>(pub &'a mut T);

impl<T: ScriptObject> ScriptObject for UEnhancedInputLibrary<'_, T> {
    const OUTPUTS: &'static [(&'static str, &'static [usize])] = T::OUTPUTS;

    /// Convert action values in the plugin before forwarding unrelated methods to the receiver.
    fn invoke(&mut self, name: &str, args: &mut [Value]) -> Result<Value, String> {
        match (name, &mut *args) {
            ("Conv_InputActionValueToBool", [Value::InputAction(v)]) => Ok(Value::Bool(
                v.iter().map(|n| n * n).sum::<f64>() >= f64::from(1e-4_f32 * 1e-4_f32),
            )),
            ("Conv_InputActionValueToAxis1D", [Value::InputAction(v)]) => Ok(Value::Double(v[0])),
            ("Conv_InputActionValueToAxis2D", [Value::InputAction(v)]) => {
                Ok(Value::Vector2([v[0], v[1]]))
            }
            ("Conv_InputActionValueToAxis3D", [Value::InputAction(v)]) => Ok(Value::Vector(*v)),
            _ => self
                .0
                .invoke(name, args)
                .map_err(|e| format!("Input receiver: {e}")),
        }
    }
}
