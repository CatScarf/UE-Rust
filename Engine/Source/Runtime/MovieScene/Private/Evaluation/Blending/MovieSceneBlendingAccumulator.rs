use crate::movie_scene_accumulated_blend_state::FMovieSceneAccumulatedBlendState;
use crate::movie_scene_section::EMovieSceneBlendType;
use std::collections::HashMap;

/// Keyed token blending accumulator matching UE 6 FMovieSceneBlendingAccumulator.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FMovieSceneBlendingAccumulator {
    pub stacks: HashMap<(u64, u32), FMovieSceneAccumulatedBlendState>,
}

impl FMovieSceneBlendingAccumulator {
    /// Push a blend token for `(object_id, actuator_id)`.
    pub fn blend_token(
        &mut self,
        object_id: u64,
        actuator_id: u32,
        blend_type: EMovieSceneBlendType,
        value: f64,
        weight: f64,
    ) {
        let state = self.stacks.entry((object_id, actuator_id)).or_default();
        match blend_type {
            EMovieSceneBlendType::Absolute => state.add_absolute(value, weight),
            EMovieSceneBlendType::Additive => state.add_additive(value, weight),
            EMovieSceneBlendType::Relative => state.add_relative(value, weight),
            EMovieSceneBlendType::AdditiveFromBase => {
                state.additive_from_base_total += value * weight;
            }
        }
    }

    /// Resolve accumulated value for `(object_id, actuator_id)` against `initial_value`.
    pub fn resolve(&self, object_id: u64, actuator_id: u32, initial_value: f64) -> f64 {
        self.stacks
            .get(&(object_id, actuator_id))
            .map(|s| s.resolve(initial_value))
            .unwrap_or(initial_value)
    }

    /// Clear all accumulated stacks after applying results.
    pub fn clear(&mut self) {
        self.stacks.clear();
    }
}
