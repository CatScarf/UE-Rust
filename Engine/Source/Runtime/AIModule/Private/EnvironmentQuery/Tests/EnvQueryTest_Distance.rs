use crate::env_query_test::UEnvQueryTest;
use crate::env_query_types::FEnvQueryItem;
use ue_core::transform::FVector;

/// Distance computation mode matching UE 6 EEnvTestDistance.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EEnvTestDistance {
    #[default]
    Distance3D = 0,
    Distance2D = 1,
    DistanceZ = 2,
    DistanceAbsoluteZ = 3,
}

/// Distance EQS filter/scoring test matching UE 6 UEnvQueryTest_Distance.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UEnvQueryTest_Distance {
    pub base: UEnvQueryTest,
    pub test_mode: EEnvTestDistance,
}

impl UEnvQueryTest_Distance {
    /// Compute distance between `pos_a` and `pos_b` under `test_mode`.
    pub fn calc_distance(&self, pos_a: FVector, pos_b: FVector) -> f32 {
        let dx = pos_b[0] - pos_a[0];
        let dy = pos_b[1] - pos_a[1];
        let dz = pos_b[2] - pos_a[2];
        match self.test_mode {
            EEnvTestDistance::Distance3D => (dx * dx + dy * dy + dz * dz).sqrt() as f32,
            EEnvTestDistance::Distance2D => (dx * dx + dy * dy).sqrt() as f32,
            EEnvTestDistance::DistanceZ => dz as f32,
            EEnvTestDistance::DistanceAbsoluteZ => dz.abs() as f32,
        }
    }

    /// Run distance filtering and scoring against `context_locations`.
    pub fn run_test(&self, items: &mut [FEnvQueryItem], context_locations: &[FVector]) {
        let mut raw_scores = vec![None; items.len()];
        for (item, slot) in items.iter_mut().zip(raw_scores.iter_mut()) {
            if item.is_discarded || context_locations.is_empty() {
                continue;
            }
            let mut best = f32::MAX;
            for &ctx in context_locations {
                let d = self.calc_distance(item.location, ctx);
                best = best.min(d);
            }
            if !self.base.passes_float_filter(best) {
                item.discard();
            } else {
                *slot = Some(best);
            }
        }
        self.base.normalize_item_scores(items, &raw_scores);
    }
}
