use crate::env_query_test::UEnvQueryTest;
use crate::env_query_types::{EEnvTestCost, FEnvQueryItem, FEnvTraceData};
use ue_core::transform::FVector;

/// Line-of-sight / geometry trace EQS test matching UE 6 UEnvQueryTest_Trace.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UEnvQueryTest_Trace {
    pub base: UEnvQueryTest,
    pub trace_data: FEnvTraceData,
    pub trace_from_context: bool,
    pub item_height_offset: f32,
    pub context_height_offset: f32,
}

impl Default for UEnvQueryTest_Trace {
    /// Initialize high-cost trace test defaulting to trace-from-context.
    fn default() -> Self {
        Self {
            base: UEnvQueryTest {
                cost: EEnvTestCost::High,
                work_on_float_values: false,
                ..UEnvQueryTest::default()
            },
            trace_data: FEnvTraceData::default(),
            trace_from_context: true,
            item_height_offset: 0.0,
            context_height_offset: 0.0,
        }
    }
}

impl UEnvQueryTest_Trace {
    /// Run trace predicate `(start, end) -> hit` for each item against `context_origin`.
    pub fn run_test<F>(&self, items: &mut [FEnvQueryItem], context_origin: FVector, mut trace_fn: F)
    where
        F: FnMut(FVector, FVector) -> bool,
    {
        let ctx_pt = [
            context_origin[0],
            context_origin[1],
            context_origin[2] + self.context_height_offset as f64,
        ];
        for item in items.iter_mut() {
            if item.is_discarded {
                continue;
            }
            let item_pt = [
                item.location[0],
                item.location[1],
                item.location[2] + self.item_height_offset as f64,
            ];
            let hit = if self.trace_from_context {
                trace_fn(ctx_pt, item_pt)
            } else {
                trace_fn(item_pt, ctx_pt)
            };
            if !self.base.passes_bool_filter(hit) {
                item.discard();
            }
        }
    }
}
