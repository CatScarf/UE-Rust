use crate::movie_scene_entity_ids::FMovieSceneEntityID;
use crate::movie_scene_entity_manager::FEntityManager;
use crate::movie_scene_entity_system_types::FEntityComponentFilter;

/// Filtered entity iterator matching UE 6 FEntityAllocationIterator.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FEntityAllocationIterator {
    pub matching_entities: Vec<FMovieSceneEntityID>,
    pub cursor: usize,
}

impl FEntityAllocationIterator {
    /// Construct an iterator over all entities in `manager` matching `filter`.
    pub fn new(manager: &FEntityManager, filter: &FEntityComponentFilter) -> Self {
        Self {
            matching_entities: manager.query(filter),
            cursor: 0,
        }
    }

    /// Advance and return the next matching FMovieSceneEntityID.
    pub fn next_entity(&mut self) -> Option<FMovieSceneEntityID> {
        let id = self.matching_entities.get(self.cursor).copied()?;
        self.cursor += 1;
        Some(id)
    }
}
