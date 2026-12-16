use crate::env_query_node::UEnvQueryNode;
use crate::env_query_types::{FEnvQueryContextData, FEnvQueryItem};

/// Base EQS item generator state matching UE 6 UEnvQueryGenerator.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UEnvQueryGenerator {
    pub base: UEnvQueryNode,
    pub option_name: String,
    pub auto_sort_tests: bool,
    pub can_run_async: bool,
}

impl UEnvQueryGenerator {
    /// Construct a named generator with UE 6 default auto-sorting enabled.
    pub fn new(option_name: impl Into<String>) -> Self {
        let name = option_name.into();
        Self {
            base: UEnvQueryNode::new(name.clone()),
            option_name: name,
            auto_sort_tests: true,
            can_run_async: false,
        }
    }
}

/// Polymorphic EQS item generator interface.
pub trait IEnvQueryGenerator {
    /// Generate candidate items from `context` into `out_items`.
    fn generate_items(&self, context: &FEnvQueryContextData, out_items: &mut Vec<FEnvQueryItem>);
}
