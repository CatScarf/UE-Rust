use crate::env_query_option::UEnvQueryOption;

/// Environment Query asset holding ordered fallback options matching UE 6 UEnvQuery.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UEnvQuery {
    pub query_name: String,
    pub options: Vec<UEnvQueryOption>,
}

impl UEnvQuery {
    /// Construct a named empty environment query.
    pub fn new(query_name: impl Into<String>) -> Self {
        Self {
            query_name: query_name.into(),
            options: Vec::new(),
        }
    }

    /// Add an option and auto-sort its tests.
    pub fn add_option(&mut self, mut option: UEnvQueryOption) {
        option.sort_tests_by_cost();
        self.options.push(option);
    }
}
