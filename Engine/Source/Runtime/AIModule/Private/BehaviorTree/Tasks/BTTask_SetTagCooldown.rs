use crate::behavior_tree_component::UBehaviorTreeComponent;
use crate::behavior_tree_types::EBTNodeResult;
use crate::bt_task_node::UBTTaskNode;

/// Tag cooldown setter task matching UE 6 UBTTask_SetTagCooldown.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UBTTask_SetTagCooldown {
    pub base: UBTTaskNode,
    pub cooldown_tag: String,
    pub add_to_existing_duration: bool,
    pub cooldown_duration: f32,
}

impl Default for UBTTask_SetTagCooldown {
    /// Initialize tag cooldown task with 5.0s default duration.
    fn default() -> Self {
        Self {
            base: UBTTaskNode::new("SetTagCooldown"),
            cooldown_tag: String::new(),
            add_to_existing_duration: false,
            cooldown_duration: 5.0,
        }
    }
}

impl UBTTask_SetTagCooldown {
    /// Apply tag cooldown on `owner_comp` and return `Succeeded`.
    pub fn execute_task(&self, owner_comp: &mut UBehaviorTreeComponent) -> EBTNodeResult {
        owner_comp.add_cooldown_tag_duration(
            self.cooldown_tag.clone(),
            self.cooldown_duration as f64,
            self.add_to_existing_duration,
        );
        EBTNodeResult::Succeeded
    }
}
