use crate::movie_scene_channel::FFrameTime;
use crate::movie_scene_entity_system::UMovieSceneEntitySystem;
use crate::movie_scene_entity_system_types::ESystemPhase;

/// Hook lifecycle event queued by UMovieSceneEvaluationHookSystem.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EEvaluationHookEvent {
    Begin,
    Update,
    End,
    Trigger,
}

/// ECS system dispatching IMovieSceneEvaluationHook events matching UE 6 UMovieSceneEvaluationHookSystem.
#[derive(Debug, Clone, PartialEq)]
pub struct UMovieSceneEvaluationHookSystem {
    pub base: UMovieSceneEntitySystem,
    pub pending_events: Vec<(u32, EEvaluationHookEvent, FFrameTime)>,
}

impl Default for UMovieSceneEvaluationHookSystem {
    /// Initialize hook system in Finalization phase.
    fn default() -> Self {
        Self {
            base: UMovieSceneEntitySystem::new("EvaluationHookSystem", ESystemPhase::Finalization),
            pending_events: Vec::new(),
        }
    }
}

impl UMovieSceneEvaluationHookSystem {
    /// Queue a hook event for dispatch during Finalization.
    pub fn add_event(&mut self, sequence_id: u32, event: EEvaluationHookEvent, time: FFrameTime) {
        self.pending_events.push((sequence_id, event, time));
    }

    /// Drain all queued hook events.
    pub fn trigger_all_events(&mut self) -> Vec<(u32, EEvaluationHookEvent, FFrameTime)> {
        std::mem::take(&mut self.pending_events)
    }
}
