use crate::movie_scene_entity_ids::FMovieSceneEntityID;

/// Keying decomposition query isolating one entity's contribution matching UE 6 FDecomposedValue.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FDecomposedValue {
    pub base_value: f64,
    pub weighted_result: f64,
    pub total_weight: f64,
    pub additive_result: f64,
}

impl FDecomposedValue {
    /// Solve the local channel value needed for `entity` to reach `desired_final_value`.
    pub fn recompose(&self, entity_weight: f64, desired_final_value: f64) -> f64 {
        let w = entity_weight.max(1e-6);
        let remaining = desired_final_value - self.additive_result;
        if self.total_weight <= 0.0 {
            remaining / w
        } else {
            ((remaining * (self.total_weight + w)) - self.weighted_result) / w
        }
    }
}

/// Decomposition request targeting a set of entities matching UE 6 FDecompositionQuery.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FDecompositionQuery {
    pub entities: Vec<FMovieSceneEntityID>,
    pub object_id: u64,
    pub is_additive: bool,
}
