/// Per-row metadata decoration on a track matching UE 6 UMovieSceneTrackRowDecoration.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UMovieSceneTrackRowDecoration {
    pub row_index: i32,
    pub row_name: String,
    pub is_muted: bool,
}
