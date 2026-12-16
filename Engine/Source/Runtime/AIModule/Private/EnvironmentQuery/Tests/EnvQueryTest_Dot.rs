use crate::env_query_test::UEnvQueryTest;
use crate::env_query_types::FEnvQueryItem;
use ue_core::transform::FVector;

/// Dot product dimensionality mode matching UE 6 EEnvTestDot.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EEnvTestDot {
    #[default]
    Dot3D = 0,
    Dot2D = 1,
}

/// Direction alignment dot-product EQS test matching UE 6 UEnvQueryTest_Dot.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UEnvQueryTest_Dot {
    pub base: UEnvQueryTest,
    pub test_mode: EEnvTestDot,
    pub absolute_value: bool,
}

impl UEnvQueryTest_Dot {
    /// Evaluate dot product between normalized `dir_a` and `dir_b` under `test_mode`.
    pub fn calc_dot(&self, dir_a: FVector, dir_b: FVector) -> f32 {
        let raw = match self.test_mode {
            EEnvTestDot::Dot3D => {
                let la = (dir_a[0] * dir_a[0] + dir_a[1] * dir_a[1] + dir_a[2] * dir_a[2]).sqrt();
                let lb = (dir_b[0] * dir_b[0] + dir_b[1] * dir_b[1] + dir_b[2] * dir_b[2]).sqrt();
                if la <= 1e-6 || lb <= 1e-6 {
                    0.0
                } else {
                    ((dir_a[0] * dir_b[0] + dir_a[1] * dir_b[1] + dir_a[2] * dir_b[2]) / (la * lb))
                        as f32
                }
            }
            EEnvTestDot::Dot2D => {
                let la = (dir_a[0] * dir_a[0] + dir_a[1] * dir_a[1]).sqrt();
                let lb = (dir_b[0] * dir_b[0] + dir_b[1] * dir_b[1]).sqrt();
                if la <= 1e-6 || lb <= 1e-6 {
                    0.0
                } else {
                    ((dir_a[0] * dir_b[0] + dir_a[1] * dir_b[1]) / (la * lb)) as f32
                }
            }
        };
        if self.absolute_value { raw.abs() } else { raw }
    }

    /// Filter and score items by dot product between `querier_forward` and `(item - querier_origin)`.
    pub fn run_test(
        &self,
        items: &mut [FEnvQueryItem],
        querier_origin: FVector,
        querier_forward: FVector,
    ) {
        let mut raw_scores = vec![None; items.len()];
        for (item, slot) in items.iter_mut().zip(raw_scores.iter_mut()) {
            if item.is_discarded {
                continue;
            }
            let diff = [
                item.location[0] - querier_origin[0],
                item.location[1] - querier_origin[1],
                item.location[2] - querier_origin[2],
            ];
            let dot = self.calc_dot(querier_forward, diff);
            if !self.base.passes_float_filter(dot) {
                item.discard();
            } else {
                *slot = Some(dot);
            }
        }
        self.base.normalize_item_scores(items, &raw_scores);
    }
}
