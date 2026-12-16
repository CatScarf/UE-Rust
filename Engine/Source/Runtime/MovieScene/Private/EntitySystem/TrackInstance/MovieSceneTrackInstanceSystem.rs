use crate::movie_scene_entity_system::UMovieSceneEntitySystem;
use crate::movie_scene_entity_system_types::ESystemPhase;
use crate::movie_scene_track_instance::UMovieSceneTrackInstance;

/// ECS system driving stateful UMovieSceneTrackInstance updates matching UE 6 UMovieSceneTrackInstanceSystem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UMovieSceneTrackInstanceSystem {
    pub base: UMovieSceneEntitySystem,
    pub instances: Vec<UMovieSceneTrackInstance>,
}

impl Default for UMovieSceneTrackInstanceSystem {
    /// Initialize track instance system in Evaluation phase.
    fn default() -> Self {
        Self {
            base: UMovieSceneEntitySystem::new("TrackInstanceSystem", ESystemPhase::Evaluation),
            instances: Vec::new(),
        }
    }
}

impl UMovieSceneTrackInstanceSystem {
    /// Register a track instance and return its slot index.
    pub fn add_instance(&mut self, instance: UMovieSceneTrackInstance) -> usize {
        let idx = self.instances.len();
        self.instances.push(instance);
        idx
    }

    /// Evaluate all active track instances.
    pub fn evaluate_all(&mut self) -> usize {
        for inst in &mut self.instances {
            inst.update_count = inst.update_count.saturating_add(1);
        }
        self.instances.len()
    }
}
