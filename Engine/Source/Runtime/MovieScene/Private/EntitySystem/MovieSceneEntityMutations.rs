use crate::movie_scene_entity_ids::{FComponentMask, FComponentTypeID};

/// Deferred structural component mutation matching UE 6 IMovieSceneEntityMutation.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FMovieSceneEntityMutation {
    pub add_mask: FComponentMask,
    pub remove_mask: FComponentMask,
}

impl FMovieSceneEntityMutation {
    /// Mark `id` to be added during structural mutation.
    pub fn add_component(&mut self, id: FComponentTypeID) {
        self.add_mask.set(id);
    }

    /// Mark `id` to be removed during structural mutation.
    pub fn remove_component(&mut self, id: FComponentTypeID) {
        self.remove_mask.set(id);
    }

    /// Compute resulting archetype mask after applying this mutation to `current`.
    pub fn apply(&self, current: FComponentMask) -> FComponentMask {
        FComponentMask((current.0 | self.add_mask.0) & !self.remove_mask.0)
    }
}
