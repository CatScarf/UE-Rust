use crate::movie_scene_pre_animated_capture_sources::FPreAnimatedCaptureSources;
use crate::movie_scene_pre_animated_object_group_manager::FPreAnimatedObjectGroupManager;
use crate::movie_scene_pre_animated_state_storage::FMovieScenePreAnimatedStateStorage;
use crate::movie_scene_restore_state_params::FRestoreStateParams;

/// Entity-linker pre-animated state coordinator matching UE 6 FPreAnimatedStateExtension.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FMovieScenePreAnimatedStateExtension {
    pub num_requests_for_global_state: u32,
    pub capture_sources: FPreAnimatedCaptureSources,
    pub object_groups: FPreAnimatedObjectGroupManager,
    pub storage: FMovieScenePreAnimatedStateStorage,
}

impl FMovieScenePreAnimatedStateExtension {
    /// Restore all captured values for `source_key` and return restored entries.
    pub fn restore_source(
        &mut self,
        source_key: u64,
        params: FRestoreStateParams,
    ) -> Vec<(u32, f64)> {
        let entries = self.capture_sources.stop_tracking(source_key);
        let mut restored = Vec::new();
        for meta in entries {
            if meta.wants_restore_state
                && let Some(val) = self.storage.restore_value(meta.entry_index, params)
            {
                restored.push((meta.entry_index, val));
            }
        }
        restored
    }
}
