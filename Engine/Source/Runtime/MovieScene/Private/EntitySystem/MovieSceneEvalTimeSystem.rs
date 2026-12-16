use crate::movie_scene_channel::FFrameTime;
use crate::movie_scene_entity_system::UMovieSceneEntitySystem;
use crate::movie_scene_entity_system_linker::UMovieSceneEntitySystemLinker;
use crate::movie_scene_entity_system_types::{ESystemPhase, FEntityComponentFilter};

/// ECS system updating EvalTime components across active entities matching UE 6 UMovieSceneEvalTimeSystem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UMovieSceneEvalTimeSystem {
    pub base: UMovieSceneEntitySystem,
}

impl Default for UMovieSceneEvalTimeSystem {
    /// Initialize eval time system in Evaluation phase.
    fn default() -> Self {
        Self {
            base: UMovieSceneEntitySystem::new("EvalTimeSystem", ESystemPhase::Evaluation),
        }
    }
}

impl UMovieSceneEvalTimeSystem {
    /// Stamp `eval_time` onto all entities in `linker` owning the EvalTime component.
    pub fn run(&self, linker: &mut UMovieSceneEntitySystemLinker, eval_time: FFrameTime) -> usize {
        let comp = linker.built_in_components.eval_time;
        let filter = FEntityComponentFilter::default().all(comp);
        let entities = linker.entity_manager.query(&filter);
        let t = eval_time.as_decimal();
        for id in &entities {
            linker.entity_manager.set_scalar(*id, comp, t);
        }
        entities.len()
    }
}
