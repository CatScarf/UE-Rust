use crate::env_query_test::UEnvQueryTest;
use crate::env_query_types::{EEnvTestCost, FEnvQueryItem};
use ue_core::transform::FVector;

/// Pathfinding test metric matching UE 6 EEnvTestPathfinding.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EEnvTestPathfinding {
    #[default]
    PathExist = 0,
    PathCost = 1,
    PathLength = 2,
}

/// Navmesh pathfinding EQS test matching UE 6 UEnvQueryTest_Pathfinding.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UEnvQueryTest_Pathfinding {
    pub base: UEnvQueryTest,
    pub test_mode: EEnvTestPathfinding,
    pub path_from_context: bool,
    pub skip_unreachable: bool,
}

impl Default for UEnvQueryTest_Pathfinding {
    /// Initialize high-cost pathfinding test defaulting to PathExist from context.
    fn default() -> Self {
        Self {
            base: UEnvQueryTest {
                cost: EEnvTestCost::High,
                ..UEnvQueryTest::default()
            },
            test_mode: EEnvTestPathfinding::PathExist,
            path_from_context: true,
            skip_unreachable: true,
        }
    }
}

impl UEnvQueryTest_Pathfinding {
    /// Evaluate path existence, cost, or length via `solver` returning `Option<(cost, length)>`.
    pub fn run_test<F>(&self, items: &mut [FEnvQueryItem], context_origin: FVector, mut solver: F)
    where
        F: FnMut(FVector, FVector) -> Option<(f32, f32)>,
    {
        let mut raw_scores = vec![None; items.len()];
        for (item, slot) in items.iter_mut().zip(raw_scores.iter_mut()) {
            if item.is_discarded {
                continue;
            }
            let (start, end) = if self.path_from_context {
                (context_origin, item.location)
            } else {
                (item.location, context_origin)
            };
            match (self.test_mode, solver(start, end)) {
                (EEnvTestPathfinding::PathExist, res) => {
                    if !self.base.passes_bool_filter(res.is_some()) {
                        item.discard();
                    } else if res.is_some() {
                        *slot = Some(1.0);
                    }
                }
                (EEnvTestPathfinding::PathCost, Some((cost, _))) => {
                    if !self.base.passes_float_filter(cost) {
                        item.discard();
                    } else {
                        *slot = Some(cost);
                    }
                }
                (EEnvTestPathfinding::PathLength, Some((_, length))) => {
                    if !self.base.passes_float_filter(length) {
                        item.discard();
                    } else {
                        *slot = Some(length);
                    }
                }
                (_, None) if self.skip_unreachable => item.discard(),
                (_, None) => {}
            }
        }
        self.base.normalize_item_scores(items, &raw_scores);
    }
}
