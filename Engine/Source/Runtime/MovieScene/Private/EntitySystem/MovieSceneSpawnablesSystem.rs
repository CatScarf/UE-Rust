use crate::movie_scene_entity_system::UMovieSceneEntitySystem;
use crate::movie_scene_entity_system_types::ESystemPhase;
use crate::movie_scene_spawn_register::FMovieSceneSpawnRegister;

/// Spawnable lifecycle ECS system matching UE 6 UMovieSceneSpawnablesSystem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UMovieSceneSpawnablesSystem {
    pub base: UMovieSceneEntitySystem,
    pub pending_spawns: Vec<(u128, u32, u64)>,
}

impl Default for UMovieSceneSpawnablesSystem {
    /// Initialize spawnables system in Spawn phase.
    fn default() -> Self {
        Self {
            base: UMovieSceneEntitySystem::new("SpawnablesSystem", ESystemPhase::Spawn),
            pending_spawns: Vec::new(),
        }
    }
}

impl UMovieSceneSpawnablesSystem {
    /// Flush queued spawn requests into `register` and return count spawned.
    pub fn run(&mut self, register: &mut FMovieSceneSpawnRegister) -> usize {
        let count = self.pending_spawns.len();
        for (guid, seq_id, obj_id) in self.pending_spawns.drain(..) {
            register.register_spawned(guid, seq_id, obj_id);
        }
        count
    }
}
