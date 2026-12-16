use crate::movie_scene_evaluation_track::FMovieSceneEvaluationTrack;
use std::collections::HashMap;

/// Compiled per-sequence evaluation template matching UE 6 FMovieSceneEvaluationTemplate.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FMovieSceneEvaluationTemplate {
    pub tracks: HashMap<u32, FMovieSceneEvaluationTrack>,
    pub sequence_signature: u128,
    pub template_serial_number: u32,
}

impl FMovieSceneEvaluationTemplate {
    /// Insert or replace an evaluation track under `track_id`.
    pub fn add_track(&mut self, track_id: u32, track: FMovieSceneEvaluationTrack) {
        self.tracks.insert(track_id, track);
        self.template_serial_number = self.template_serial_number.wrapping_add(1);
    }

    /// Retrieve an evaluation track by `track_id`.
    pub fn find_track(&self, track_id: u32) -> Option<&FMovieSceneEvaluationTrack> {
        self.tracks.get(&track_id)
    }
}
