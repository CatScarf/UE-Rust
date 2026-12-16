use crate::env_query_generator::UEnvQueryGenerator;
use crate::env_query_test::UEnvQueryTest;

/// Single generator-plus-tests option in an EQS asset matching UE 6 UEnvQueryOption.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UEnvQueryOption {
    pub generator: UEnvQueryGenerator,
    pub tests: Vec<UEnvQueryTest>,
}

impl UEnvQueryOption {
    /// Sort tests by UE 6 cost tier and filtering priority when auto-sorting is enabled.
    pub fn sort_tests_by_cost(&mut self) {
        if !self.generator.auto_sort_tests {
            return;
        }
        self.tests
            .sort_by_key(|t| (t.cost, !t.is_filtering(), t.test_order));
    }
}
