use crate::movie_scene_entity_system_types::FInstanceHandle;
use std::collections::HashMap;

/// Active sequence instance registry matching UE 6 FInstanceRegistry.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FInstanceRegistry {
    pub next_id: u16,
    pub next_serial: u16,
    pub active_instances: HashMap<FInstanceHandle, String>,
}

impl FInstanceRegistry {
    /// Allocate a new FInstanceHandle for `sequence_name`.
    pub fn allocate_root_instance(&mut self, sequence_name: impl Into<String>) -> FInstanceHandle {
        self.next_id = self.next_id.wrapping_add(1);
        self.next_serial = self.next_serial.wrapping_add(1).max(1);
        let handle = FInstanceHandle {
            instance_id: self.next_id,
            serial_number: self.next_serial,
        };
        self.active_instances.insert(handle, sequence_name.into());
        handle
    }

    /// Destroy an active instance handle.
    pub fn destroy_instance(&mut self, handle: FInstanceHandle) -> bool {
        self.active_instances.remove(&handle).is_some()
    }
}
