use crate::movie_scene_sequence_transform::FMovieSceneSequenceTransform;
use std::collections::HashMap;

/// Sub-sequence entry stored inside a compiled hierarchy matching UE 6 FMovieSceneSubSequenceData.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FMovieSceneSubSequenceData {
    pub sequence_name: String,
    pub root_to_sequence_transform: FMovieSceneSequenceTransform,
    pub hierarchical_bias: i16,
    pub parent_id: u32,
}

/// Flattened hierarchy of nested sub-sequences matching UE 6 FMovieSceneSequenceHierarchy.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FMovieSceneSequenceHierarchy {
    pub sub_sequences: HashMap<u32, FMovieSceneSubSequenceData>,
}

impl FMovieSceneSequenceHierarchy {
    /// Add or replace sub-sequence metadata for `sequence_id`.
    pub fn add(&mut self, sequence_id: u32, data: FMovieSceneSubSequenceData) {
        self.sub_sequences.insert(sequence_id, data);
    }

    /// Look up sub-sequence metadata by `sequence_id`.
    pub fn find_sub_data(&self, sequence_id: u32) -> Option<&FMovieSceneSubSequenceData> {
        self.sub_sequences.get(&sequence_id)
    }
}
