use crate::movie_scene_player::IMovieScenePlayer;
use crate::movie_scene_spawn_register::FMovieSceneSpawnRegister;
use crate::movie_scene_time_controller::EMovieScenePlayerStatus;

/// Legacy compatibility player wrapper matching UE 6 FMovieSceneLegacyPlayer.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FMovieSceneLegacyPlayer {
    pub status: EMovieScenePlayerStatus,
    pub spawn_register: FMovieSceneSpawnRegister,
}

impl IMovieScenePlayer for FMovieSceneLegacyPlayer {
    /// Return current playback status.
    fn get_playback_status(&self) -> EMovieScenePlayerStatus {
        self.status
    }

    /// Update playback status.
    fn set_playback_status(&mut self, status: EMovieScenePlayerStatus) {
        self.status = status;
    }

    /// Borrow spawn register.
    fn get_spawn_register(&self) -> &FMovieSceneSpawnRegister {
        &self.spawn_register
    }

    /// Mutably borrow spawn register.
    fn get_spawn_register_mut(&mut self) -> &mut FMovieSceneSpawnRegister {
        &mut self.spawn_register
    }
}
