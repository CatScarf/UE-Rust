/// Track-wide evaluation implementation flags matching UE 6 FMovieSceneTrackImplementation.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FMovieSceneTrackImplementation {
    pub enable_overrides: u16,
}
