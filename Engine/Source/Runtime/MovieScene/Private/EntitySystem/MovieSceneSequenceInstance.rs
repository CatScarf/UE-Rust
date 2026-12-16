use crate::movie_scene_entity_ledger::FEntityLedger;
use crate::movie_scene_entity_system_types::FInstanceHandle;
use crate::movie_scene_playback::FMovieSceneEvaluationRange;

/// Runtime ECS sequence instance matching UE 6 FSequenceInstance.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FSequenceInstance {
    pub instance_handle: FInstanceHandle,
    pub sequence_id: u32,
    pub ledger: FEntityLedger,
    pub last_eval_range: FMovieSceneEvaluationRange,
    pub is_finished: bool,
}

impl FSequenceInstance {
    /// Update this sequence instance over `eval_range`.
    pub fn update(&mut self, eval_range: FMovieSceneEvaluationRange) {
        self.last_eval_range = eval_range;
    }

    /// Mark sequence instance finished and unlink tracked entities.
    pub fn finish(&mut self) -> usize {
        self.is_finished = true;
        self.ledger.unlink_everything().len()
    }
}
