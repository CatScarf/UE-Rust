use crate::blackboard_component::UBlackboardComponent;
use crate::value_or_bb_key::FValueOrBBKey;
use ue_core::transform::FVector;

/// Blueprint accessor helpers for FValueOrBBKey matching UE 6 UValueOrBBKeyBlueprintUtility.
pub struct UValueOrBBKeyBlueprintUtility;

impl UValueOrBBKeyBlueprintUtility {
    /// Resolve a float ValueOrBBKey against `blackboard`.
    pub fn get_float(param: &FValueOrBBKey<f32>, blackboard: Option<&UBlackboardComponent>) -> f32 {
        param.get_value(blackboard)
    }

    /// Resolve an int32 ValueOrBBKey against `blackboard`.
    pub fn get_int32(param: &FValueOrBBKey<i32>, blackboard: Option<&UBlackboardComponent>) -> i32 {
        param.get_value(blackboard)
    }

    /// Resolve a bool ValueOrBBKey against `blackboard`.
    pub fn get_bool(
        param: &FValueOrBBKey<bool>,
        blackboard: Option<&UBlackboardComponent>,
    ) -> bool {
        param.get_value(blackboard)
    }

    /// Resolve a vector ValueOrBBKey against `blackboard`.
    pub fn get_vector(
        param: &FValueOrBBKey<FVector>,
        blackboard: Option<&UBlackboardComponent>,
    ) -> FVector {
        param.get_value(blackboard)
    }
}
