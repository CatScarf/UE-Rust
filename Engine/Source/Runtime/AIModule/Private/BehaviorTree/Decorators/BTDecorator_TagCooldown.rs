use crate::behavior_tree_component::UBehaviorTreeComponent;
use crate::bt_decorator::UBTDecorator;

/// Shared gameplay-tag cooldown gate decorator matching UE 6 UBTDecorator_TagCooldown.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UBTDecorator_TagCooldown {
    pub base: UBTDecorator,
    pub cooldown_tag: String,
    pub cooldown_duration: f32,
    pub add_to_existing_duration: bool,
    pub activates_cooldown: bool,
}

impl Default for UBTDecorator_TagCooldown {
    /// Initialize tag cooldown decorator with 5.0s duration and activation enabled.
    fn default() -> Self {
        Self {
            base: UBTDecorator::default(),
            cooldown_tag: String::new(),
            cooldown_duration: 5.0,
            add_to_existing_duration: false,
            activates_cooldown: true,
        }
    }
}

impl UBTDecorator_TagCooldown {
    /// Evaluate whether `cooldown_tag` has expired on `owner_comp`.
    pub fn calculate_raw_condition_value(&self, owner_comp: &UBehaviorTreeComponent) -> bool {
        let end_time = owner_comp.get_tag_cooldown_end_time(&self.cooldown_tag);
        let raw = owner_comp.current_time >= end_time;
        self.base.apply_inversion(raw)
    }

    /// Start or extend tag cooldown on deactivation when `activates_cooldown` is true.
    pub fn on_node_deactivation(&self, owner_comp: &mut UBehaviorTreeComponent) {
        if self.activates_cooldown && !self.cooldown_tag.is_empty() {
            owner_comp.add_cooldown_tag_duration(
                self.cooldown_tag.clone(),
                self.cooldown_duration as f64,
                self.add_to_existing_duration,
            );
        }
    }
}
