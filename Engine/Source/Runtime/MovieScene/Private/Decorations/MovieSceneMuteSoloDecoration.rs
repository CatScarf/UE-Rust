/// Track/section mute and solo state decoration matching UE 6 UMovieSceneMuteSoloDecoration.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UMovieSceneMuteSoloDecoration {
    pub muted_tracks: Vec<String>,
    pub solo_tracks: Vec<String>,
}

impl UMovieSceneMuteSoloDecoration {
    /// Return true when `track_name` is actively muted given current solo and mute sets.
    pub fn is_track_muted(&self, track_name: &str) -> bool {
        if self.muted_tracks.iter().any(|t| t == track_name) {
            return true;
        }
        if !self.solo_tracks.is_empty() && !self.solo_tracks.iter().any(|t| t == track_name) {
            return true;
        }
        false
    }
}
