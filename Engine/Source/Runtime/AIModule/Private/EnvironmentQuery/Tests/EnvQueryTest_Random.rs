use crate::env_query_test::UEnvQueryTest;
use crate::env_query_types::FEnvQueryItem;

/// Uniform random jitter scoring EQS test matching UE 6 UEnvQueryTest_Random.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UEnvQueryTest_Random {
    pub base: UEnvQueryTest,
}

impl UEnvQueryTest_Random {
    /// Assign deterministic LCG-derived scores in `[0, 1]` and normalize across surviving items.
    pub fn run_test(&self, items: &mut [FEnvQueryItem], seed: &mut u64) {
        let mut raw_scores = vec![None; items.len()];
        for (item, slot) in items.iter_mut().zip(raw_scores.iter_mut()) {
            if item.is_discarded {
                continue;
            }
            *seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let value = ((*seed >> 40) as f32) / ((1u32 << 24) as f32);
            if !self.base.passes_float_filter(value) {
                item.discard();
            } else {
                *slot = Some(value);
            }
        }
        self.base.normalize_item_scores(items, &raw_scores);
    }
}
