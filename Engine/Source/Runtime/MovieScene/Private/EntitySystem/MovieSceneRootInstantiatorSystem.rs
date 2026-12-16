use crate::movie_scene_entity_instantiator_system::UMovieSceneEntityInstantiatorSystem;

/// Root sequence entity instantiator system matching UE 6 UMovieSceneRootInstantiatorSystem.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UMovieSceneRootInstantiatorSystem {
    pub base: UMovieSceneEntityInstantiatorSystem,
    pub pending_root_instances: Vec<u16>,
}

impl UMovieSceneRootInstantiatorSystem {
    /// Enqueue a root instance ID for instantiation.
    pub fn queue_root_instance(&mut self, instance_id: u16) {
        if !self.pending_root_instances.contains(&instance_id) {
            self.pending_root_instances.push(instance_id);
        }
    }
}
