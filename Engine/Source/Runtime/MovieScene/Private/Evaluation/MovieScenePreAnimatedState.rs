use crate::movie_scene_pre_animated_state_extension::FMovieScenePreAnimatedStateExtension;
use crate::movie_scene_restore_state_params::FRestoreStateParams;

/// Player-facing pre-animated state facade matching UE 6 FMovieScenePreAnimatedState.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FMovieScenePreAnimatedState {
    pub global_capture_enabled: bool,
    pub extension: FMovieScenePreAnimatedStateExtension,
}

impl FMovieScenePreAnimatedState {
    /// Enable global state capture for all subsequent evaluations.
    pub fn enable_global_pre_animated_state_capture(&mut self) {
        self.global_capture_enabled = true;
        self.extension.num_requests_for_global_state += 1;
    }

    /// Restore all state captured under `source_key`.
    pub fn restore_pre_animated_state(&mut self, source_key: u64) -> Vec<(u32, f64)> {
        self.extension
            .restore_source(source_key, FRestoreStateParams::default())
    }
}
