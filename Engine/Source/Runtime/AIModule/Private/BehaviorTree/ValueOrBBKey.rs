use crate::blackboard_component::UBlackboardComponent;
use crate::blackboard_key::FBlackboardKey;
use crate::blackboard_key_type::FBlackboardValue;
use ue_core::transform::FVector;

/// Literal-or-blackboard-key parameter wrapper matching UE 6 FValueOrBBKey_Float/Int/Bool/Vector.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FValueOrBBKey<T> {
    pub default_value: T,
    pub key_name: String,
    pub key_id: FBlackboardKey,
}

impl<T: Copy> FValueOrBBKey<T> {
    /// Construct a constant literal value without blackboard indirection.
    pub fn from_literal(default_value: T) -> Self {
        Self {
            default_value,
            key_name: String::new(),
            key_id: FBlackboardKey::INVALID,
        }
    }
}

impl FValueOrBBKey<f32> {
    /// Resolve float from `blackboard` when key is bound, else return `default_value`.
    pub fn get_value(&self, blackboard: Option<&UBlackboardComponent>) -> f32 {
        if !self.key_name.is_empty()
            && let Some(bb) = blackboard
            && let Some(FBlackboardValue::Float(v)) = bb.get_value(bb.get_key_id(&self.key_name))
        {
            return *v;
        }
        self.default_value
    }
}

impl FValueOrBBKey<i32> {
    /// Resolve int from `blackboard` when key is bound, else return `default_value`.
    pub fn get_value(&self, blackboard: Option<&UBlackboardComponent>) -> i32 {
        if !self.key_name.is_empty()
            && let Some(bb) = blackboard
            && let Some(FBlackboardValue::Int(v)) = bb.get_value(bb.get_key_id(&self.key_name))
        {
            return *v;
        }
        self.default_value
    }
}

impl FValueOrBBKey<bool> {
    /// Resolve bool from `blackboard` when key is bound, else return `default_value`.
    pub fn get_value(&self, blackboard: Option<&UBlackboardComponent>) -> bool {
        if !self.key_name.is_empty()
            && let Some(bb) = blackboard
            && let Some(FBlackboardValue::Bool(v)) = bb.get_value(bb.get_key_id(&self.key_name))
        {
            return *v;
        }
        self.default_value
    }
}

impl FValueOrBBKey<FVector> {
    /// Resolve vector from `blackboard` when key is bound, else return `default_value`.
    pub fn get_value(&self, blackboard: Option<&UBlackboardComponent>) -> FVector {
        if !self.key_name.is_empty()
            && let Some(bb) = blackboard
            && let Some(FBlackboardValue::Vector(v)) = bb.get_value(bb.get_key_id(&self.key_name))
        {
            return *v;
        }
        self.default_value
    }
}
