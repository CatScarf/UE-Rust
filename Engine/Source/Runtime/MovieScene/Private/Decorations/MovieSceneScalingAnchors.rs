use crate::movie_scene_channel::FFrameNumber;
use std::collections::HashMap;

/// Anchor pair mapping original frame to scaled frame matching UE 6 FMovieSceneScalingAnchor.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FMovieSceneScalingAnchor {
    pub position: FFrameNumber,
    pub duration: i32,
}

/// Non-linear section scaling anchor table matching UE 6 UMovieSceneScalingAnchors.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UMovieSceneScalingAnchors {
    pub initial_anchors: HashMap<u128, FMovieSceneScalingAnchor>,
    pub current_anchors: HashMap<u128, FMovieSceneScalingAnchor>,
}

impl UMovieSceneScalingAnchors {
    /// Record an initial and current anchor for `id`.
    pub fn set_anchor(&mut self, id: u128, anchor: FMovieSceneScalingAnchor) {
        self.initial_anchors.entry(id).or_insert(anchor);
        self.current_anchors.insert(id, anchor);
    }
}
