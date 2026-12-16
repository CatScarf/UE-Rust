use crate::movie_scene_channel::FFrameNumber;

/// Timeline bookmark marker matching UE 6 FMovieSceneMarkedFrame.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FMovieSceneMarkedFrame {
    pub frame_number: FFrameNumber,
    pub label: String,
    pub comment: String,
    pub color: [f32; 4],
    pub is_determinism_fence: bool,
    pub is_inclusive_time_space: bool,
}

impl FMovieSceneMarkedFrame {
    /// Construct a labeled marked frame at `frame_number`.
    pub fn new(frame_number: FFrameNumber, label: impl Into<String>) -> Self {
        Self {
            frame_number,
            label: label.into(),
            comment: String::new(),
            color: [0.0, 1.0, 1.0, 0.4],
            is_determinism_fence: false,
            is_inclusive_time_space: false,
        }
    }
}
