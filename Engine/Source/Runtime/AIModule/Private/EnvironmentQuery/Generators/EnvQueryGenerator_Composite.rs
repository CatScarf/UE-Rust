use crate::env_query_generator::UEnvQueryGenerator;

/// Multi-generator composite wrapper matching UE 6 UEnvQueryGenerator_Composite.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UEnvQueryGenerator_Composite {
    pub base: UEnvQueryGenerator,
    pub generator_names: Vec<String>,
    pub allow_different_item_types: bool,
    pub has_matching_item_type: bool,
}

impl Default for UEnvQueryGenerator_Composite {
    /// Initialize composite generator requiring matching item types by default.
    fn default() -> Self {
        Self {
            base: UEnvQueryGenerator::new("Composite"),
            generator_names: Vec::new(),
            allow_different_item_types: false,
            has_matching_item_type: true,
        }
    }
}
