use crate::behavior_tree_types::FBlackboardKeySelector;
use crate::blackboard_component::UBlackboardComponent;
use ue_core::transform::FVector;

/// Blueprint convenience library for blackboard access in BT nodes matching UE 6 UBTFunctionLibrary.
pub struct UBTFunctionLibrary;

impl UBTFunctionLibrary {
    /// Read a bool value via `key` from `blackboard`.
    pub fn get_blackboard_value_as_bool(
        blackboard: &UBlackboardComponent,
        key: &FBlackboardKeySelector,
    ) -> bool {
        blackboard.get_value_as_bool(&key.selected_key_name)
    }

    /// Write a bool value via `key` into `blackboard`.
    pub fn set_blackboard_value_as_bool(
        blackboard: &mut UBlackboardComponent,
        key: &FBlackboardKeySelector,
        value: bool,
    ) {
        blackboard.set_value_as_bool(&key.selected_key_name, value);
    }

    /// Read a float value via `key` from `blackboard`.
    pub fn get_blackboard_value_as_float(
        blackboard: &UBlackboardComponent,
        key: &FBlackboardKeySelector,
    ) -> f32 {
        blackboard.get_value_as_float(&key.selected_key_name)
    }

    /// Write a float value via `key` into `blackboard`.
    pub fn set_blackboard_value_as_float(
        blackboard: &mut UBlackboardComponent,
        key: &FBlackboardKeySelector,
        value: f32,
    ) {
        blackboard.set_value_as_float(&key.selected_key_name, value);
    }

    /// Read a vector value via `key` from `blackboard`.
    pub fn get_blackboard_value_as_vector(
        blackboard: &UBlackboardComponent,
        key: &FBlackboardKeySelector,
    ) -> Option<FVector> {
        blackboard.get_value_as_vector(&key.selected_key_name)
    }

    /// Write a vector value via `key` into `blackboard`.
    pub fn set_blackboard_value_as_vector(
        blackboard: &mut UBlackboardComponent,
        key: &FBlackboardKeySelector,
        value: FVector,
    ) {
        blackboard.set_value_as_vector(&key.selected_key_name, value);
    }
}
