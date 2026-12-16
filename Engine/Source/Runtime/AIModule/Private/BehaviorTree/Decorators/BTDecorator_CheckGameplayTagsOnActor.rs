use crate::behavior_tree_types::FBlackboardKeySelector;
use crate::bt_decorator::UBTDecorator;

/// Gameplay tag match policy matching UE 6 EGameplayContainerMatchType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EGameplayTagMatchMode {
    #[default]
    Any = 0,
    All = 1,
}

/// Actor gameplay tag query decorator matching UE 6 UBTDecorator_CheckGameplayTagsOnActor.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UBTDecorator_CheckGameplayTagsOnActor {
    pub base: UBTDecorator,
    pub actor_to_check: FBlackboardKeySelector,
    pub tags_to_match: EGameplayTagMatchMode,
    pub gameplay_tags: Vec<String>,
}

impl UBTDecorator_CheckGameplayTagsOnActor {
    /// Evaluate tag containment against `actor_tags` using `tags_to_match`.
    pub fn evaluate_tags(&self, actor_tags: &[String]) -> bool {
        let raw = match self.tags_to_match {
            EGameplayTagMatchMode::Any => self.gameplay_tags.iter().any(|t| actor_tags.contains(t)),
            EGameplayTagMatchMode::All => self.gameplay_tags.iter().all(|t| actor_tags.contains(t)),
        };
        self.base.apply_inversion(raw)
    }
}
