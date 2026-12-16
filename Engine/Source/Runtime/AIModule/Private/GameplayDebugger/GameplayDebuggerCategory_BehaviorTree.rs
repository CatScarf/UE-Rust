/// Gameplay debugger BehaviorTree category matching UE 6 FGameplayDebuggerCategory_BehaviorTree.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FGameplayDebuggerCategory_BehaviorTree {
    pub tree_name: String,
    pub active_node_description: String,
    pub blackboard_entries: Vec<(String, String)>,
}
