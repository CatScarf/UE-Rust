use crate::movie_scene_restore_state_params::FRestoreStateParams;
use std::collections::HashMap;

/// Generic pre-animated value storage matching UE 6 IPreAnimatedStorage / TPreAnimatedStateStorage.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FMovieScenePreAnimatedStateStorage {
    pub saved_values: HashMap<u32, f64>,
}

impl FMovieScenePreAnimatedStateStorage {
    /// Save initial scalar value under `storage_index` if not already cached.
    pub fn save_value(&mut self, storage_index: u32, value: f64) {
        self.saved_values.entry(storage_index).or_insert(value);
    }

    /// Restore and remove saved value for `storage_index`.
    pub fn restore_value(
        &mut self,
        storage_index: u32,
        _params: FRestoreStateParams,
    ) -> Option<f64> {
        self.saved_values.remove(&storage_index)
    }
}
