use crate::movie_scene_compiled_volatility_manager::FMovieSceneCompiledVolatilityManager;
use crate::movie_scene_segment_compiler::{FMovieSceneCompiledSegment, FMovieSceneSegmentCompiler};
use crate::movie_scene_sequence::UMovieSceneSequence;
use std::collections::HashMap;

/// Handle referencing compiled sequence data matching UE 6 FMovieSceneCompiledDataID.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct FMovieSceneCompiledDataID(pub u32);

/// Compiled sequence entry stored by UMovieSceneCompiledDataManager.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FMovieSceneCompiledSequenceData {
    pub sequence_name: String,
    pub signature: u128,
    pub track_segments: Vec<Vec<FMovieSceneCompiledSegment>>,
}

/// Global cache of compiled Sequencer evaluation data matching UE 6 UMovieSceneCompiledDataManager.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UMovieSceneCompiledDataManager {
    pub next_id: u32,
    pub entries: HashMap<FMovieSceneCompiledDataID, FMovieSceneCompiledSequenceData>,
    pub volatility: FMovieSceneCompiledVolatilityManager,
}

impl UMovieSceneCompiledDataManager {
    /// Compile all tracks in `sequence` and return its FMovieSceneCompiledDataID.
    pub fn compile(&mut self, sequence: &UMovieSceneSequence) -> FMovieSceneCompiledDataID {
        let id = FMovieSceneCompiledDataID(self.next_id.max(1));
        self.next_id = id.0.saturating_add(1);
        let track_segments = sequence
            .movie_scene
            .tracks
            .iter()
            .map(|t| FMovieSceneSegmentCompiler::compile(&t.sections))
            .collect();
        let sig = sequence.movie_scene.base.get_signature();
        self.volatility.check_and_update(id.0, sig);
        self.entries.insert(
            id,
            FMovieSceneCompiledSequenceData {
                sequence_name: sequence.sequence_name.clone(),
                signature: sig,
                track_segments,
            },
        );
        id
    }

    /// Retrieve compiled data entry for `id`.
    pub fn find_entry(
        &self,
        id: FMovieSceneCompiledDataID,
    ) -> Option<&FMovieSceneCompiledSequenceData> {
        self.entries.get(&id)
    }
}
