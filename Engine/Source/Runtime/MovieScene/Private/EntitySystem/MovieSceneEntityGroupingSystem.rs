use crate::movie_scene_entity_ids::FMovieSceneEntityID;
use crate::movie_scene_entity_system::UMovieSceneEntitySystem;
use crate::movie_scene_entity_system_types::ESystemPhase;
use std::collections::HashMap;

/// Entity group key handle matching UE 6 FEntityGroupID.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FEntityGroupID {
    pub policy_index: u16,
    pub group_index: u32,
}

/// Entity grouping system matching UE 6 UMovieSceneEntityGroupingSystem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UMovieSceneEntityGroupingSystem {
    pub base: UMovieSceneEntitySystem,
    pub next_group_index: u32,
    pub entity_groups: HashMap<FMovieSceneEntityID, FEntityGroupID>,
}

impl Default for UMovieSceneEntityGroupingSystem {
    /// Initialize grouping system in Instantiation phase.
    fn default() -> Self {
        Self {
            base: UMovieSceneEntitySystem::new("EntityGroupingSystem", ESystemPhase::Instantiation),
            next_group_index: 0,
            entity_groups: HashMap::new(),
        }
    }
}

impl UMovieSceneEntityGroupingSystem {
    /// Assign `entity` to a group ID under `policy_index`.
    pub fn assign_group(
        &mut self,
        entity: FMovieSceneEntityID,
        policy_index: u16,
    ) -> FEntityGroupID {
        let group = FEntityGroupID {
            policy_index,
            group_index: self.next_group_index,
        };
        self.next_group_index = self.next_group_index.saturating_add(1);
        self.entity_groups.insert(entity, group);
        group
    }
}
