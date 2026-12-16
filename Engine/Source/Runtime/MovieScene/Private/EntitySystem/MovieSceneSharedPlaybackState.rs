use crate::movie_scene_compiled_data_manager::FMovieSceneCompiledDataID;
use crate::movie_scene_playback_capabilities::FMovieScenePlaybackCapabilities;

/// Shared state container for a root sequence and its sub-sequences matching UE 6 FSharedPlaybackState.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FSharedPlaybackState {
    pub root_sequence_name: String,
    pub compiled_data_id: FMovieSceneCompiledDataID,
    pub capabilities: FMovieScenePlaybackCapabilities,
    pub playback_context_id: u64,
}
