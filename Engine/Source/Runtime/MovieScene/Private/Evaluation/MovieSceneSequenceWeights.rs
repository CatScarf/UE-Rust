use std::collections::HashMap;

/// Dynamic per-sequence blend weight registry matching UE 6 FMovieSceneSequenceWeights.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FMovieSceneSequenceWeights {
    pub weights: HashMap<u32, f64>,
}

impl FMovieSceneSequenceWeights {
    /// Set blend weight for `sequence_id`.
    pub fn set_weight(&mut self, sequence_id: u32, weight: f64) {
        self.weights.insert(sequence_id, weight);
    }

    /// Return blend weight for `sequence_id`, defaulting to `1.0`.
    pub fn get_weight(&self, sequence_id: u32) -> f64 {
        self.weights.get(&sequence_id).copied().unwrap_or(1.0)
    }
}
