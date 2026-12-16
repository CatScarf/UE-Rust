use crate::behavior_tree_component::UBehaviorTreeComponent;
use crate::bt_decorator::UBTDecorator;

/// Tag cooldown setter decorator matching UE 6 UBTDecorator_SetTagCooldown.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UBTDecorator_SetTagCooldown {
    pub base: UBTDecorator,
    pub cooldown_tag: String,
    pub cooldown_duration: f32,
    pub add_to_existing_duration: bool,
}

impl Default for UBTDecorator_SetTagCooldown {
    /// Initialize set-tag-cooldown decorator with 5.0s default duration.
    fn default() -> Self {
        Self {
            base: UBTDecorator::default(),
            cooldown_tag: String::new(),
            cooldown_duration: 5.0,
            add_to_existing_duration: false,
        }
    }
}

impl UBTDecorator_SetTagCooldown {
    /// Apply tag cooldown on `owner_comp` when branch finishes.
    pub fn on_node_deactivation(&self, owner_comp: &mut UBehaviorTreeComponent) {
        if !self.cooldown_tag.is_empty() {
            owner_comp.add_cooldown_tag_duration(
                self.cooldown_tag.clone(),
                self.cooldown_duration as f64,
                self.add_to_existing_duration,
            );
        }
    }
}
