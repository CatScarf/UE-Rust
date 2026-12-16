use crate::movie_scene_spawn_section::UMovieSceneSpawnSection;
use crate::movie_scene_track::UMovieSceneTrack;

/// Track controlling spawnable actor lifetime matching UE 6 UMovieSceneSpawnTrack.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UMovieSceneSpawnTrack {
    pub base: UMovieSceneTrack,
    pub spawn_sections: Vec<UMovieSceneSpawnSection>,
    pub object_guid: u128,
}
