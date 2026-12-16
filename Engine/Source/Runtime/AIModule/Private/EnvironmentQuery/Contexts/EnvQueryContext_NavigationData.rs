use crate::env_query_context::UEnvQueryContext;
use crate::env_query_types::FEnvQueryContextData;

/// Navigation data context provider matching UE 6 UEnvQueryContext_NavigationData.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UEnvQueryContext_NavigationData {
    pub nav_data_name: String,
    pub nav_data_actor_id: u64,
}

impl UEnvQueryContext for UEnvQueryContext_NavigationData {
    /// Provide the configured navigation data actor ID when valid.
    fn provide_context(
        &self,
        _querier_data: &FEnvQueryContextData,
        context_data: &mut FEnvQueryContextData,
    ) {
        if self.nav_data_actor_id != 0 {
            context_data.actor_ids.push(self.nav_data_actor_id);
        }
    }
}
