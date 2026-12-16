use crate::movie_scene_entity_system_types::ESystemPhase;

/// Base ECS evaluation system descriptor matching UE 6 UMovieSceneEntitySystem.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UMovieSceneEntitySystem {
    pub system_name: String,
    pub phase: ESystemPhase,
    pub graph_id: u16,
    pub is_relevant: bool,
}

impl UMovieSceneEntitySystem {
    /// Construct a named entity system assigned to `phase`.
    pub fn new(system_name: impl Into<String>, phase: ESystemPhase) -> Self {
        Self {
            system_name: system_name.into(),
            phase,
            graph_id: u16::MAX,
            is_relevant: true,
        }
    }
}
