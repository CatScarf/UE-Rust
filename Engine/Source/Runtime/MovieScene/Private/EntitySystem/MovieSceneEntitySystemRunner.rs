use crate::movie_scene_entity_system_linker::UMovieSceneEntitySystemLinker;
use crate::movie_scene_entity_system_types::ESystemPhase;

/// Queued runner evaluation request matching UE 6 FMovieSceneUpdateRequest.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FMovieSceneUpdateRequest {
    pub instance_id: u16,
    pub flush_immediately: bool,
}

/// Sequencer ECS frame update state machine matching UE 6 FMovieSceneEntitySystemRunner.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FMovieSceneEntitySystemRunner {
    pub current_phase: ESystemPhase,
    pub queued_updates: Vec<FMovieSceneUpdateRequest>,
    pub flush_count: u64,
}

impl FMovieSceneEntitySystemRunner {
    /// Queue an evaluation update for `instance_id`.
    pub fn queue_update(&mut self, instance_id: u16, flush_immediately: bool) {
        self.queued_updates.push(FMovieSceneUpdateRequest {
            instance_id,
            flush_immediately,
        });
    }

    /// Execute Spawn -> Instantiation -> Evaluation -> Finalization phases across `linker`.
    pub fn flush(&mut self, linker: &UMovieSceneEntitySystemLinker) -> usize {
        if self.queued_updates.is_empty() {
            return 0;
        }
        let phases = [
            ESystemPhase::Spawn,
            ESystemPhase::Instantiation,
            ESystemPhase::Evaluation,
            ESystemPhase::Finalization,
        ];
        let mut executed_systems = 0usize;
        for phase in phases {
            self.current_phase = phase;
            executed_systems += linker.system_graph.update_execution_order(phase).len();
        }
        self.current_phase = ESystemPhase::None;
        self.queued_updates.clear();
        self.flush_count = self.flush_count.saturating_add(1);
        executed_systems
    }
}
