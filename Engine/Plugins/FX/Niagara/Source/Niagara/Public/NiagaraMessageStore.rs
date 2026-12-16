use std::collections::BTreeMap;
use std::sync::Arc;

/// Message object stored in a Niagara message store.
pub trait INiagaraMessageDataBase {
    /// Return whether this message has the same contents as another.
    fn equals(&self, other: &dyn INiagaraMessageDataBase) -> bool;
}

/// Map of message identifiers to messages plus dismissed identifiers.
#[derive(Default)]
pub struct FNiagaraMessageStore {
    messages: BTreeMap<u128, Arc<dyn INiagaraMessageDataBase>>,
    dismissed_message_keys: Vec<u128>,
}

impl FNiagaraMessageStore {
    /// Create an empty message store.
    pub fn new() -> Self {
        Self::default()
    }

    /// Return all stored messages.
    pub fn get_messages(&self) -> &BTreeMap<u128, Arc<dyn INiagaraMessageDataBase>> {
        &self.messages
    }

    /// Replace all messages and clear dismissals.
    pub fn set_messages(
        &mut self,
        message_key_to_message_map: BTreeMap<u128, Arc<dyn INiagaraMessageDataBase>>,
    ) {
        self.messages = message_key_to_message_map;
        self.dismissed_message_keys.clear();
    }

    /// Add a message unless an equal one is already stored for the key.
    pub fn add_message(
        &mut self,
        message_key: u128,
        new_message: Arc<dyn INiagaraMessageDataBase>,
    ) {
        let is_equal = self
            .messages
            .get(&message_key)
            .is_some_and(|existing| existing.equals(new_message.as_ref()));
        if !is_equal {
            self.messages.insert(message_key, new_message);
        }
    }

    /// Remove a message and its dismissal marker.
    pub fn remove_message(&mut self, message_key: u128) {
        self.messages.remove(&message_key);
        self.dismissed_message_keys
            .retain(|key| *key != message_key);
    }

    /// Mark a message as dismissed.
    pub fn dismiss_message(&mut self, message_key: u128) {
        if !self.dismissed_message_keys.contains(&message_key) {
            self.dismissed_message_keys.push(message_key);
        }
    }

    /// Return whether a message has been dismissed.
    pub fn is_message_dismissed(&self, message_key: u128) -> bool {
        self.dismissed_message_keys.contains(&message_key)
    }

    /// Return whether any message has been dismissed.
    pub fn has_dismissed_messages(&self) -> bool {
        !self.dismissed_message_keys.is_empty()
    }

    /// Clear all dismissal markers.
    pub fn clear_dismissed_messages(&mut self) {
        self.dismissed_message_keys.clear();
    }
}
