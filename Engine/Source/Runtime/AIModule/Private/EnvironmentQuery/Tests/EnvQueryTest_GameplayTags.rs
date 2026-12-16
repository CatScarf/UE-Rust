use crate::env_query_test::UEnvQueryTest;
use crate::env_query_types::FEnvQueryItem;

/// Gameplay tag query filter EQS test matching UE 6 UEnvQueryTest_GameplayTags.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UEnvQueryTest_GameplayTags {
    pub base: UEnvQueryTest,
    pub required_tags: Vec<String>,
    pub reject_incompatible_items: bool,
}

impl UEnvQueryTest_GameplayTags {
    /// Filter items whose tag sets contain all `required_tags`.
    pub fn run_test<F>(&self, items: &mut [FEnvQueryItem], mut get_tags: F)
    where
        F: FnMut(u64) -> Option<Vec<String>>,
    {
        for item in items.iter_mut() {
            if item.is_discarded {
                continue;
            }
            let matches = match get_tags(item.actor_id) {
                Some(tags) => self.required_tags.iter().all(|req| tags.contains(req)),
                None => !self.reject_incompatible_items,
            };
            if !self.base.passes_bool_filter(matches) {
                item.discard();
            }
        }
    }
}
