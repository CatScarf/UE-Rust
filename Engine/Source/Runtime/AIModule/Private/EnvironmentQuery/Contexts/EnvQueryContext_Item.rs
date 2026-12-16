use crate::env_query_context::UEnvQueryContext;
use crate::env_query_types::FEnvQueryContextData;

/// Self-referencing item context marker matching UE 6 UEnvQueryContext_Item.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct UEnvQueryContext_Item;

impl UEnvQueryContext for UEnvQueryContext_Item {
    /// Item context is resolved per-item by tests; no static querier data is appended.
    fn provide_context(
        &self,
        _querier_data: &FEnvQueryContextData,
        _context_data: &mut FEnvQueryContextData,
    ) {
    }
}
