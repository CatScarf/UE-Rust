use crate::env_query_types::{EEnvQueryRunMode, FEnvNamedValue, FEnvQueryResult};
use crate::eqs_rendering_component::UEQSRenderingComponent;

/// Interactive EQS preview pawn matching UE 6 AEQSTestingPawn.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct AEQSTestingPawn {
    pub query_name: String,
    pub query_params: Vec<FEnvNamedValue>,
    pub time_limit_per_step: f32,
    pub step_to_debug_draw: i32,
    pub query_mode: EEnvQueryRunMode,
    pub should_be_visible_in_game: bool,
    pub tick_during_game: bool,
    pub rendering_component: UEQSRenderingComponent,
    pub last_result: Option<FEnvQueryResult>,
}

impl AEQSTestingPawn {
    /// Apply a completed query result and refresh the debug rendering component.
    pub fn apply_query_result(&mut self, result: FEnvQueryResult) {
        self.rendering_component
            .update_debug_items(result.items.clone());
        self.last_result = Some(result);
    }
}
