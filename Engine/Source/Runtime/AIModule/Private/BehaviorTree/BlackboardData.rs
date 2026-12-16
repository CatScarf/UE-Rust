use crate::blackboard_key::FBlackboardKey;
use crate::blackboard_key_type::FBlackboardValue;

/// Single key schema entry matching UE 6 FBlackboardEntry.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FBlackboardEntry {
    pub entry_name: String,
    pub default_value: FBlackboardValue,
    pub instance_synced: bool,
}

/// Hierarchical blackboard key schema asset matching UE 6 UBlackboardData.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UBlackboardData {
    pub parent_keys: Vec<FBlackboardEntry>,
    pub keys: Vec<FBlackboardEntry>,
    pub has_synchronized_keys: bool,
}

impl UBlackboardData {
    /// Register a new key entry and return its assigned FBlackboardKey.
    pub fn add_key(
        &mut self,
        entry_name: impl Into<String>,
        default_value: FBlackboardValue,
        instance_synced: bool,
    ) -> FBlackboardKey {
        if instance_synced {
            self.has_synchronized_keys = true;
        }
        let id = (self.parent_keys.len() + self.keys.len()) as u16;
        self.keys.push(FBlackboardEntry {
            entry_name: entry_name.into(),
            default_value,
            instance_synced,
        });
        FBlackboardKey(id)
    }

    /// Return total key count including inherited parent keys.
    pub fn get_num_keys(&self) -> usize {
        self.parent_keys.len() + self.keys.len()
    }

    /// Resolve key ID from `name`, or `FBlackboardKey::INVALID`.
    pub fn get_key_id(&self, name: &str) -> FBlackboardKey {
        for (idx, entry) in self.parent_keys.iter().chain(self.keys.iter()).enumerate() {
            if entry.entry_name == name {
                return FBlackboardKey(idx as u16);
            }
        }
        FBlackboardKey::INVALID
    }

    /// Retrieve schema entry metadata for `key`.
    pub fn get_key(&self, key: FBlackboardKey) -> Option<&FBlackboardEntry> {
        let idx = key.0 as usize;
        if idx < self.parent_keys.len() {
            self.parent_keys.get(idx)
        } else {
            self.keys.get(idx - self.parent_keys.len())
        }
    }
}
