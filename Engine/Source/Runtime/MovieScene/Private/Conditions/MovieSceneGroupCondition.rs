use crate::movie_scene_condition::UMovieSceneCondition;

/// Boolean combination operator matching UE 6 EMovieSceneGroupConditionOperator.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EMovieSceneGroupConditionOperator {
    #[default]
    And = 0,
    Or = 1,
    Xor = 2,
}

/// Composite boolean condition matching UE 6 UMovieSceneGroupCondition.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UMovieSceneGroupCondition {
    pub base: UMovieSceneCondition,
    pub operator: EMovieSceneGroupConditionOperator,
    pub sub_conditions: Vec<UMovieSceneCondition>,
}

impl UMovieSceneGroupCondition {
    /// Combine `raw_values` across `sub_conditions` under `operator`.
    pub fn evaluate_group(&self, raw_values: &[bool]) -> bool {
        let evaluated: Vec<bool> = self
            .sub_conditions
            .iter()
            .zip(raw_values.iter())
            .map(|(cond, &val)| cond.evaluate_condition(val))
            .collect();
        let combined = match self.operator {
            EMovieSceneGroupConditionOperator::And => evaluated.iter().all(|&v| v),
            EMovieSceneGroupConditionOperator::Or => evaluated.iter().any(|&v| v),
            EMovieSceneGroupConditionOperator::Xor => {
                evaluated.iter().filter(|&&v| v).count() % 2 == 1
            }
        };
        self.base.evaluate_condition(combined)
    }
}
