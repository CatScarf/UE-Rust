use std::collections::HashMap;

/// Spawned object record tracked by Sequencer matching UE 6 FMovieSceneSpawnRegister entry.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FMovieSceneSpawnedObject {
    pub object_id: u64,
    pub template_id: u128,
    pub sequence_id: u32,
    pub owned_by_sequencer: bool,
}

/// Lifecycle registry for Sequencer-spawned objects matching UE 6 FMovieSceneSpawnRegister.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FMovieSceneSpawnRegister {
    pub register: HashMap<(u128, u32), FMovieSceneSpawnedObject>,
}

impl FMovieSceneSpawnRegister {
    /// Register a newly spawned object for `(binding_id, sequence_id)`.
    pub fn register_spawned(&mut self, binding_id: u128, sequence_id: u32, object_id: u64) {
        self.register.insert(
            (binding_id, sequence_id),
            FMovieSceneSpawnedObject {
                object_id,
                template_id: binding_id,
                sequence_id,
                owned_by_sequencer: true,
            },
        );
    }

    /// Look up an active spawned object ID.
    pub fn find_spawned_object(&self, binding_id: u128, sequence_id: u32) -> Option<u64> {
        self.register
            .get(&(binding_id, sequence_id))
            .map(|e| e.object_id)
    }

    /// Destroy and unregister a spawned object for `(binding_id, sequence_id)`.
    pub fn destroy_spawned_object(&mut self, binding_id: u128, sequence_id: u32) -> Option<u64> {
        self.register
            .remove(&(binding_id, sequence_id))
            .map(|e| e.object_id)
    }

    /// Destroy all objects belonging to `sequence_id`.
    pub fn destroy_objects_by_sequence(&mut self, sequence_id: u32) -> usize {
        let before = self.register.len();
        self.register.retain(|&(_, seq), _| seq != sequence_id);
        before - self.register.len()
    }
}
