use crate::movie_scene_entity_ids::{FComponentMask, FMovieSceneEntityID};
use crate::movie_scene_entity_manager::FEntityManager;

/// Section/track entity producer interface matching UE 6 IMovieSceneEntityProvider.
pub trait IMovieSceneEntityProvider {
    /// Import entity representation into `entity_manager` and return its FMovieSceneEntityID.
    fn import_entity(
        &self,
        entity_manager: &mut FEntityManager,
        base_mask: FComponentMask,
    ) -> FMovieSceneEntityID;
}
