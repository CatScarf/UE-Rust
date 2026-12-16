use std::collections::BTreeMap;

/// Comparable message payload stored in `FNiagaraMessageStoreImpl`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraStoredMessage {
    pub class_name: String,
    pub message_text: String,
    pub severity: u8,
}

/// Keyed editor message and dismissal store matching UE `FNiagaraMessageStore`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraMessageStoreImpl {
    pub message_key_to_message_map: BTreeMap<[u32; 4], FNiagaraStoredMessage>,
    pub dismissed_message_keys: Vec<[u32; 4]>,
}

impl FNiagaraMessageStoreImpl {
    /// Return reference to all keyed messages (`GetMessages`).
    pub fn get_messages(&self) -> &BTreeMap<[u32; 4], FNiagaraStoredMessage> {
        &self.message_key_to_message_map
    }

    /// Replace all messages and clear dismissed keys (`SetMessages`).
    pub fn set_messages(&mut self, messages: BTreeMap<[u32; 4], FNiagaraStoredMessage>) {
        self.message_key_to_message_map = messages;
        self.dismissed_message_keys.clear();
    }

    /// Insert or update `new_message` only when absent or unequal (`AddMessage`).
    pub fn add_message(&mut self, key: [u32; 4], new_message: FNiagaraStoredMessage) -> bool {
        if self.message_key_to_message_map.get(&key) == Some(&new_message) {
            return false;
        }
        self.message_key_to_message_map.insert(key, new_message);
        true
    }

    /// Remove message and its dismissal record (`RemoveMessage`).
    pub fn remove_message(&mut self, key: [u32; 4]) {
        self.message_key_to_message_map.remove(&key);
        self.dismissed_message_keys.retain(|&k| k != key);
    }

    /// Mark `key` dismissed without duplicates (`DismissMessage`).
    pub fn dismiss_message(&mut self, key: [u32; 4]) {
        if !self.dismissed_message_keys.contains(&key) {
            self.dismissed_message_keys.push(key);
        }
    }

    /// Return true when `key` is dismissed (`IsMessageDismissed`).
    pub fn is_message_dismissed(&self, key: [u32; 4]) -> bool {
        self.dismissed_message_keys.contains(&key)
    }

    /// Return true when at least one message is dismissed (`HasDismissedMessages`).
    pub fn has_dismissed_messages(&self) -> bool {
        !self.dismissed_message_keys.is_empty()
    }

    /// Clear all dismissed keys (`ClearDismissedMessages`).
    pub fn clear_dismissed_messages(&mut self) {
        self.dismissed_message_keys.clear();
    }
}

/// Weak source-object + store pair matching `FNiagaraMessageSourceAndStore`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FNiagaraMessageSourceAndStore {
    pub source_id: Option<u64>,
    pub store_id: u64,
}

impl FNiagaraMessageSourceAndStore {
    /// Return store identifier only while weak source remains valid (`GetStore`).
    pub fn get_store_id(&self) -> Option<u64> {
        self.source_id.map(|_| self.store_id)
    }
}
