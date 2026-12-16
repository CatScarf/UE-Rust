use crate::movie_scene_object_binding_id::FMovieSceneObjectBindingID;
use std::collections::HashMap;

/// Runtime binding override map matching UE 6 UMovieSceneBindingOverrides.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UMovieSceneBindingOverrides {
    pub overrides: HashMap<FMovieSceneObjectBindingID, (Vec<u64>, bool)>,
}

impl UMovieSceneBindingOverrides {
    /// Replace or append runtime actor IDs for `binding`.
    pub fn set_binding(
        &mut self,
        binding: FMovieSceneObjectBindingID,
        actor_ids: Vec<u64>,
        allow_bindings_from_asset: bool,
    ) {
        self.overrides
            .insert(binding, (actor_ids, allow_bindings_from_asset));
    }

    /// Resolve overridden actor IDs for `binding`.
    pub fn locate_bound_objects(
        &self,
        binding: &FMovieSceneObjectBindingID,
    ) -> Option<(&[u64], bool)> {
        self.overrides
            .get(binding)
            .map(|(ids, allow)| (ids.as_slice(), *allow))
    }

    /// Remove all runtime binding overrides.
    pub fn reset_bindings(&mut self) {
        self.overrides.clear();
    }
}
