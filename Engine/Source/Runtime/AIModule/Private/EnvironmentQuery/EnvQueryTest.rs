use crate::env_query_node::UEnvQueryNode;
use crate::env_query_types;

/// Base EQS filter and scoring test matching UE 6 UEnvQueryTest.
#[derive(Debug, Clone, PartialEq)]
pub struct UEnvQueryTest {
    pub base: UEnvQueryNode,
    pub test_order: i32,
    pub test_purpose: env_query_types::EEnvTestPurpose,
    pub cost: env_query_types::EEnvTestCost,
    pub filter_type: env_query_types::EEnvTestFilterType,
    pub scoring_equation: env_query_types::EEnvTestScoreEquation,
    pub clamp_min_type: env_query_types::EEnvQueryTestClamping,
    pub clamp_max_type: env_query_types::EEnvQueryTestClamping,
    pub normalization_type: env_query_types::EEQSNormalizationType,
    pub bool_value: bool,
    pub float_value_min: f32,
    pub float_value_max: f32,
    pub score_clamp_min: f32,
    pub score_clamp_max: f32,
    pub scoring_factor: f32,
    pub reference_value: f32,
    pub define_reference_value: bool,
    pub work_on_float_values: bool,
}

impl Default for UEnvQueryTest {
    /// Initialize EQS test defaults matching UE 6 UEnvQueryTest constructor.
    fn default() -> Self {
        Self {
            base: UEnvQueryNode::new("EnvQueryTest"),
            test_order: 0,
            test_purpose: env_query_types::EEnvTestPurpose::FilterAndScore,
            cost: env_query_types::EEnvTestCost::Low,
            filter_type: env_query_types::EEnvTestFilterType::Range,
            scoring_equation: env_query_types::EEnvTestScoreEquation::Linear,
            clamp_min_type: env_query_types::EEnvQueryTestClamping::None,
            clamp_max_type: env_query_types::EEnvQueryTestClamping::None,
            normalization_type: env_query_types::EEQSNormalizationType::Absolute,
            bool_value: true,
            float_value_min: 0.0,
            float_value_max: f32::MAX,
            score_clamp_min: 0.0,
            score_clamp_max: 1.0,
            scoring_factor: 1.0,
            reference_value: 0.0,
            define_reference_value: false,
            work_on_float_values: true,
        }
    }
}

impl UEnvQueryTest {
    /// Return true when this test filters items.
    pub fn is_filtering(&self) -> bool {
        matches!(
            self.test_purpose,
            env_query_types::EEnvTestPurpose::Filter
                | env_query_types::EEnvTestPurpose::FilterAndScore
        )
    }

    /// Return true when this test scores items.
    pub fn is_scoring(&self) -> bool {
        matches!(
            self.test_purpose,
            env_query_types::EEnvTestPurpose::Score
                | env_query_types::EEnvTestPurpose::FilterAndScore
        )
    }

    /// Evaluate whether a float value passes this test's filter range.
    pub fn passes_float_filter(&self, value: f32) -> bool {
        if !self.is_filtering() {
            return true;
        }
        match self.filter_type {
            env_query_types::EEnvTestFilterType::Minimum => value >= self.float_value_min,
            env_query_types::EEnvTestFilterType::Maximum => value <= self.float_value_max,
            env_query_types::EEnvTestFilterType::Range => {
                value >= self.float_value_min && value <= self.float_value_max
            }
            env_query_types::EEnvTestFilterType::Match => {
                (value - self.float_value_min).abs() <= 1e-4
            }
        }
    }

    /// Evaluate whether a boolean result passes this test's match filter.
    pub fn passes_bool_filter(&self, value: bool) -> bool {
        if !self.is_filtering() {
            return true;
        }
        value == self.bool_value
    }

    /// Apply UE 6 UEnvQueryTest::NormalizeItemScores across `raw_scores` and accumulate into `items`.
    pub fn normalize_item_scores(
        &self,
        items: &mut [env_query_types::FEnvQueryItem],
        raw_scores: &[Option<f32>],
    ) {
        if !self.is_scoring() || items.len() != raw_scores.len() {
            return;
        }
        let mut min_score = match self.clamp_min_type {
            env_query_types::EEnvQueryTestClamping::FilterThreshold => self.float_value_min,
            env_query_types::EEnvQueryTestClamping::SpecifiedValue => self.score_clamp_min,
            env_query_types::EEnvQueryTestClamping::None => {
                if self.normalization_type == env_query_types::EEQSNormalizationType::Absolute {
                    0.0
                } else {
                    f32::MAX
                }
            }
        };
        let mut max_score = match self.clamp_max_type {
            env_query_types::EEnvQueryTestClamping::FilterThreshold => self.float_value_max,
            env_query_types::EEnvQueryTestClamping::SpecifiedValue => self.score_clamp_max,
            env_query_types::EEnvQueryTestClamping::None => -f32::MAX,
        };
        if self.clamp_min_type == env_query_types::EEnvQueryTestClamping::None
            || self.clamp_max_type == env_query_types::EEnvQueryTestClamping::None
        {
            for (item, score_opt) in items.iter().zip(raw_scores.iter()) {
                if item.is_discarded {
                    continue;
                }
                if let Some(raw) = *score_opt {
                    if self.clamp_min_type == env_query_types::EEnvQueryTestClamping::None {
                        min_score = min_score.min(raw);
                    }
                    if self.clamp_max_type == env_query_types::EEnvQueryTestClamping::None {
                        max_score = max_score.max(raw);
                    }
                }
            }
        }
        let range = max_score - min_score;
        for (item, score_opt) in items.iter_mut().zip(raw_scores.iter()) {
            if item.is_discarded {
                continue;
            }
            let Some(raw) = *score_opt else {
                continue;
            };
            let clamped = raw.clamp(min_score.min(max_score), max_score.max(min_score));
            let normalized = if range.abs() <= 1e-6 {
                1.0
            } else {
                ((clamped - min_score) / range).clamp(0.0, 1.0)
            };
            let curved = match self.scoring_equation {
                env_query_types::EEnvTestScoreEquation::Linear => normalized,
                env_query_types::EEnvTestScoreEquation::Square => normalized * normalized,
                env_query_types::EEnvTestScoreEquation::InverseLinear => 1.0 - normalized,
                env_query_types::EEnvTestScoreEquation::SquareRoot => normalized.sqrt(),
                env_query_types::EEnvTestScoreEquation::Constant => 1.0,
            };
            item.score += curved * self.scoring_factor;
        }
    }
}
