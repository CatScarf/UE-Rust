use crate::movie_scene_track::UMovieSceneTrack;

/// Track group bound to a single possessable or spawnable GUID matching UE 6 FMovieSceneBinding.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FMovieSceneBinding {
    pub object_guid: u128,
    pub binding_name: String,
    pub tracks: Vec<UMovieSceneTrack>,
    pub sorting_order: i32,
}

impl FMovieSceneBinding {
    /// Construct a binding for `object_guid` with `binding_name`.
    pub fn new(object_guid: u128, binding_name: impl Into<String>) -> Self {
        Self {
            object_guid,
            binding_name: binding_name.into(),
            tracks: Vec::new(),
            sorting_order: -1,
        }
    }

    /// Append a track to this binding.
    pub fn add_track(&mut self, track: UMovieSceneTrack) {
        self.tracks.push(track);
    }
}
