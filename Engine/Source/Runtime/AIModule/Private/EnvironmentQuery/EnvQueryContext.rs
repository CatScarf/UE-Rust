use crate::env_query_types::FEnvQueryContextData;

/// Abstract EQS context provider matching UE 6 UEnvQueryContext.
pub trait UEnvQueryContext {
    /// Populate `context_data` with locations, rotations, or actors for a query.
    fn provide_context(
        &self,
        querier_data: &FEnvQueryContextData,
        context_data: &mut FEnvQueryContextData,
    );
}
