use crate::env_query_context::UEnvQueryContext;
use crate::env_query_types::FEnvQueryContextData;
use ue_core::transform::FVector;

/// Blueprint-extensible EQS context provider matching UE 6 UEnvQueryContext_BlueprintBase.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UEnvQueryContext_BlueprintBase {
    pub provided_locations: Vec<FVector>,
    pub provided_actor_ids: Vec<u64>,
}

impl UEnvQueryContext for UEnvQueryContext_BlueprintBase {
    /// Emit configured blueprint locations and actors into `context_data`.
    fn provide_context(
        &self,
        _querier_data: &FEnvQueryContextData,
        context_data: &mut FEnvQueryContextData,
    ) {
        context_data
            .locations
            .extend_from_slice(&self.provided_locations);
        context_data
            .actor_ids
            .extend_from_slice(&self.provided_actor_ids);
    }
}
