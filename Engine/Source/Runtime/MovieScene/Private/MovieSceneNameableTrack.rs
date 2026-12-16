use crate::movie_scene_track::UMovieSceneTrack;

/// Track supporting custom display name and row labels matching UE 6 UMovieSceneNameableTrack.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UMovieSceneNameableTrack {
    pub base: UMovieSceneTrack,
    pub display_name: String,
    pub row_display_names: Vec<String>,
}

impl UMovieSceneNameableTrack {
    /// Return custom display name or fall back to base track name.
    pub fn get_display_name(&self) -> &str {
        if self.display_name.is_empty() {
            &self.base.track_name
        } else {
            &self.display_name
        }
    }
}
