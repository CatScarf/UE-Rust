use crate::built_in_component_types::FBuiltInComponentTypes;
use crate::movie_scene_component_registry::FComponentRegistry;
use crate::movie_scene_entity_manager::FEntityManager;
use crate::movie_scene_entity_system_graphs::FMovieSceneEntitySystemGraph;
use crate::movie_scene_pre_animated_state_extension::FMovieScenePreAnimatedStateExtension;

/// Central Sequencer ECS linker owning EntityManager, SystemGraph, and PreAnimatedState matching UE 6 UMovieSceneEntitySystemLinker.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UMovieSceneEntitySystemLinker {
    pub component_registry: FComponentRegistry,
    pub built_in_components: FBuiltInComponentTypes,
    pub entity_manager: FEntityManager,
    pub system_graph: FMovieSceneEntitySystemGraph,
    pub pre_animated_state: FMovieScenePreAnimatedStateExtension,
}

impl UMovieSceneEntitySystemLinker {
    /// Create a linker with all built-in Sequencer component types pre-registered.
    pub fn new() -> Self {
        let mut component_registry = FComponentRegistry::default();
        let built_in_components = FBuiltInComponentTypes::register_all(&mut component_registry);
        Self {
            component_registry,
            built_in_components,
            entity_manager: FEntityManager::default(),
            system_graph: FMovieSceneEntitySystemGraph::default(),
            pre_animated_state: FMovieScenePreAnimatedStateExtension::default(),
        }
    }
}
