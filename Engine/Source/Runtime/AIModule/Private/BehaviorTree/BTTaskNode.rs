use crate::behavior_tree_types::EBTNodeResult;
use crate::bt_node::UBTNode;
use crate::bt_service::UBTService;

/// Base executable leaf task matching UE 6 UBTTaskNode.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UBTTaskNode {
    pub base: UBTNode,
    pub services: Vec<UBTService>,
    pub ignore_restart_self: bool,
    pub notify_tick: bool,
    pub notify_task_finished: bool,
}

impl UBTTaskNode {
    /// Construct a named task node.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            base: UBTNode::new(name),
            ..Self::default()
        }
    }

    /// Default immediate task execution result.
    pub fn default_execute(&self) -> EBTNodeResult {
        EBTNodeResult::Succeeded
    }
}
