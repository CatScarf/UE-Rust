use crate::behavior_tree::UBehaviorTree;
use crate::behavior_tree_component::UBehaviorTreeComponent;
use crate::behavior_tree_types::EBTNodeResult;
use crate::bt_task_node::UBTTaskNode;

/// Runtime-swappable dynamic subtree task matching UE 6 UBTTask_RunBehaviorDynamic.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UBTTask_RunBehaviorDynamic {
    pub base: UBTTaskNode,
    pub injection_tag: String,
    pub default_behavior_asset: Option<UBehaviorTree>,
}

impl UBTTask_RunBehaviorDynamic {
    /// Resolve dynamic subtree from `owner_comp` or fall back to `default_behavior_asset`.
    pub fn resolve_subtree<'a>(
        &'a self,
        owner_comp: &'a UBehaviorTreeComponent,
    ) -> Option<&'a UBehaviorTree> {
        owner_comp
            .dynamic_subtrees
            .get(&self.injection_tag)
            .or(self.default_behavior_asset.as_ref())
    }

    /// Execute dynamic subtree lookup and report `InProgress` or `Failed`.
    pub fn execute_task(&self, owner_comp: &UBehaviorTreeComponent) -> EBTNodeResult {
        if self.resolve_subtree(owner_comp).is_some() {
            EBTNodeResult::InProgress
        } else {
            EBTNodeResult::Failed
        }
    }
}
