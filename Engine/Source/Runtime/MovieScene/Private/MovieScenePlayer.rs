use crate::movie_scene_spawn_register::FMovieSceneSpawnRegister;
use crate::movie_scene_time_controller::EMovieScenePlayerStatus;

/// Core playback interface matching UE 6 IMovieScenePlayer.
pub trait IMovieScenePlayer {
    /// Return current player playback status.
    fn get_playback_status(&self) -> EMovieScenePlayerStatus;

    /// Set playback status.
    fn set_playback_status(&mut self, status: EMovieScenePlayerStatus);

    /// Access the spawn register owned by this player.
    fn get_spawn_register(&self) -> &FMovieSceneSpawnRegister;

    /// Mutably access the spawn register owned by this player.
    fn get_spawn_register_mut(&mut self) -> &mut FMovieSceneSpawnRegister;
}
