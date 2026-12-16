use crate::movie_scene_blending_accumulator::FMovieSceneBlendingAccumulator;
use crate::movie_scene_execution_tokens::FMovieSceneExecutionTokens;
use crate::movie_scene_playback::FMovieSceneEvaluationRange;

/// Legacy track template evaluator matching UE 6 FMovieSceneTrackEvaluator.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FMovieSceneTrackEvaluator {
    pub last_range: FMovieSceneEvaluationRange,
    pub execution_tokens: FMovieSceneExecutionTokens,
    pub blending_accumulator: FMovieSceneBlendingAccumulator,
    pub evaluated_frames: u64,
}

impl FMovieSceneTrackEvaluator {
    /// Record an evaluation pass over `range` and increment evaluation counter.
    pub fn evaluate(&mut self, range: FMovieSceneEvaluationRange) {
        self.last_range = range;
        self.evaluated_frames = self.evaluated_frames.saturating_add(1);
    }

    /// Flush queued execution tokens and clear blending state.
    pub fn finish(&mut self) -> usize {
        let count = self.execution_tokens.drain_sorted().len();
        self.blending_accumulator.clear();
        count
    }
}
