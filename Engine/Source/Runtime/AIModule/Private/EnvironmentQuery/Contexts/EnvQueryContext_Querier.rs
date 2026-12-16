use crate::env_query_context::UEnvQueryContext;
use crate::env_query_types::FEnvQueryContextData;

/// Default querier context provider matching UE 6 UEnvQueryContext_Querier.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct UEnvQueryContext_Querier;

impl UEnvQueryContext for UEnvQueryContext_Querier {
    /// Forward querier locations, rotations, and actor IDs into `context_data`.
    fn provide_context(
        &self,
        querier_data: &FEnvQueryContextData,
        context_data: &mut FEnvQueryContextData,
    ) {
        context_data
            .locations
            .extend_from_slice(&querier_data.locations);
        context_data
            .rotations
            .extend_from_slice(&querier_data.rotations);
        context_data
            .actor_ids
            .extend_from_slice(&querier_data.actor_ids);
    }
}
