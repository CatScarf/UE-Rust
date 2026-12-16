use crate::blackboard_data::UBlackboardData;
use crate::bt_composite_node::UBTCompositeNode;
use crate::bt_decorator::UBTDecorator;
use crate::bt_task_node::UBTTaskNode;

/// Behavior tree asset storing root composite, tasks, and blackboard schema matching UE 6 UBehaviorTree.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UBehaviorTree {
    pub tree_name: String,
    pub composites: Vec<UBTCompositeNode>,
    pub tasks: Vec<UBTTaskNode>,
    pub root_decorators: Vec<UBTDecorator>,
    pub blackboard_asset: Option<UBlackboardData>,
}

impl UBehaviorTree {
    /// Construct a named empty behavior tree asset.
    pub fn new(tree_name: impl Into<String>) -> Self {
        Self {
            tree_name: tree_name.into(),
            ..Self::default()
        }
    }

    /// Return the root composite node at index 0, if present.
    pub fn get_root_node(&self) -> Option<&UBTCompositeNode> {
        self.composites.first()
    }
}
