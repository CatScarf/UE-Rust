use std::any::Any;
use std::sync::Arc;

/// Update notification context for a data channel publish.
pub struct FNiagaraDataChannelUpdateContext {
    pub reader: Option<Arc<dyn Any + Send + Sync>>,
    pub first_new_data_index: i32,
    pub last_new_data_index: i32,
    pub new_element_count: i32,
}

impl Default for FNiagaraDataChannelUpdateContext {
    /// Create an empty update context.
    fn default() -> Self {
        Self {
            reader: None,
            first_new_data_index: 0,
            last_new_data_index: 0,
            new_element_count: 0,
        }
    }
}

impl FNiagaraDataChannelUpdateContext {
    /// Create an update context with an optional reader and index range.
    pub fn new(
        reader: Option<Arc<dyn Any + Send + Sync>>,
        first_new_data_index: i32,
        last_new_data_index: i32,
        new_element_count: i32,
    ) -> Self {
        Self {
            reader,
            first_new_data_index,
            last_new_data_index,
            new_element_count,
        }
    }
}
