use crate::blackboard_data::UBlackboardData;
use crate::blackboard_key::FBlackboardKey;
use crate::blackboard_key_type::{EBlackboardCompare, FBlackboardValue};
use std::collections::HashMap;
use ue_core::transform::FVector;

/// Blackboard observer continuation status matching UE 6 EBlackboardNotificationResult.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EBlackboardNotificationResult {
    RemoveObserver = 0,
    #[default]
    ContinueObserving = 1,
}

/// Runtime AI blackboard storage and observer manager matching UE 6 UBlackboardComponent.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UBlackboardComponent {
    pub blackboard_asset: UBlackboardData,
    pub values: Vec<FBlackboardValue>,
    pub change_revisions: HashMap<FBlackboardKey, u64>,
    pub paused_observers: bool,
    pub queued_notifications: Vec<FBlackboardKey>,
}

impl UBlackboardComponent {
    /// Initialize runtime storage slots from `asset` defaults.
    pub fn initialize_blackboard(&mut self, asset: UBlackboardData) {
        self.values = asset
            .parent_keys
            .iter()
            .chain(asset.keys.iter())
            .map(|e| e.default_value.clone())
            .collect();
        self.blackboard_asset = asset;
        self.change_revisions.clear();
        self.queued_notifications.clear();
    }

    /// Resolve a key name to its FBlackboardKey handle.
    pub fn get_key_id(&self, key_name: &str) -> FBlackboardKey {
        self.blackboard_asset.get_key_id(key_name)
    }

    /// Read raw FBlackboardValue for `key`.
    pub fn get_value(&self, key: FBlackboardKey) -> Option<&FBlackboardValue> {
        self.values.get(key.0 as usize)
    }

    /// Write `value` into `key`, increment its revision, and queue change notification.
    pub fn set_value(&mut self, key: FBlackboardKey, value: FBlackboardValue) -> bool {
        let Some(slot) = self.values.get_mut(key.0 as usize) else {
            return false;
        };
        if *slot != value {
            *slot = value;
            *self.change_revisions.entry(key).or_insert(0) += 1;
            self.queued_notifications.push(key);
        }
        true
    }

    /// Clear `key` back to `FBlackboardValue::Unset`.
    pub fn clear_value(&mut self, key: FBlackboardKey) {
        self.set_value(key, FBlackboardValue::Unset);
    }

    /// Read bool value by key name.
    pub fn get_value_as_bool(&self, key_name: &str) -> bool {
        match self.get_value(self.get_key_id(key_name)) {
            Some(FBlackboardValue::Bool(v)) => *v,
            _ => false,
        }
    }

    /// Write bool value by key name.
    pub fn set_value_as_bool(&mut self, key_name: &str, value: bool) -> bool {
        let key = self.get_key_id(key_name);
        self.set_value(key, FBlackboardValue::Bool(value))
    }

    /// Read int value by key name.
    pub fn get_value_as_int(&self, key_name: &str) -> i32 {
        match self.get_value(self.get_key_id(key_name)) {
            Some(FBlackboardValue::Int(v)) => *v,
            _ => 0,
        }
    }

    /// Write int value by key name.
    pub fn set_value_as_int(&mut self, key_name: &str, value: i32) -> bool {
        let key = self.get_key_id(key_name);
        self.set_value(key, FBlackboardValue::Int(value))
    }

    /// Read float value by key name.
    pub fn get_value_as_float(&self, key_name: &str) -> f32 {
        match self.get_value(self.get_key_id(key_name)) {
            Some(FBlackboardValue::Float(v)) => *v,
            _ => 0.0,
        }
    }

    /// Write float value by key name.
    pub fn set_value_as_float(&mut self, key_name: &str, value: f32) -> bool {
        let key = self.get_key_id(key_name);
        self.set_value(key, FBlackboardValue::Float(value))
    }

    /// Read vector value by key name.
    pub fn get_value_as_vector(&self, key_name: &str) -> Option<FVector> {
        match self.get_value(self.get_key_id(key_name)) {
            Some(FBlackboardValue::Vector(v)) => Some(*v),
            _ => None,
        }
    }

    /// Write vector value by key name.
    pub fn set_value_as_vector(&mut self, key_name: &str, value: FVector) -> bool {
        let key = self.get_key_id(key_name);
        self.set_value(key, FBlackboardValue::Vector(value))
    }

    /// Read object ID value by key name.
    pub fn get_value_as_object(&self, key_name: &str) -> Option<u64> {
        match self.get_value(self.get_key_id(key_name)) {
            Some(FBlackboardValue::Object(id)) if *id != 0 => Some(*id),
            _ => None,
        }
    }

    /// Write object ID value by key name.
    pub fn set_value_as_object(&mut self, key_name: &str, object_id: u64) -> bool {
        let key = self.get_key_id(key_name);
        self.set_value(key, FBlackboardValue::Object(object_id))
    }

    /// Compare two keys on this blackboard matching UE 6 UBlackboardComponent::CompareKeyValues.
    pub fn compare_key_values(
        &self,
        key_a: FBlackboardKey,
        key_b: FBlackboardKey,
    ) -> EBlackboardCompare {
        match (self.get_value(key_a), self.get_value(key_b)) {
            (Some(a), Some(b)) => a.compare(b),
            _ => EBlackboardCompare::NotEqual,
        }
    }
}
