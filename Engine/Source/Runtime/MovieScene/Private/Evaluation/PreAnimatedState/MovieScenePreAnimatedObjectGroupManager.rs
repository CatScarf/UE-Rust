use std::collections::HashMap;

/// Group handle clustering pre-animated state entries by bound object matching UE 6 FPreAnimatedObjectGroupManager.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FPreAnimatedObjectGroupManager {
    pub object_to_group: HashMap<u64, u32>,
    pub next_group_id: u32,
}

impl FPreAnimatedObjectGroupManager {
    /// Allocate or return existing group handle for `object_id`.
    pub fn make_group_for_object(&mut self, object_id: u64) -> u32 {
        if let Some(&id) = self.object_to_group.get(&object_id) {
            return id;
        }
        let id = self.next_group_id.max(1);
        self.next_group_id = id.saturating_add(1);
        self.object_to_group.insert(object_id, id);
        id
    }
}
