use crate::behavior_tree_types::EBTNodeResult;
use crate::bt_composite_node::{EBTCompositeKind, UBTCompositeNode};

/// Left-to-right fallback selector composite matching UE 6 UBTComposite_Selector.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UBTComposite_Selector {
    pub base: UBTCompositeNode,
}

impl Default for UBTComposite_Selector {
    /// Initialize selector composite node.
    fn default() -> Self {
        Self {
            base: UBTCompositeNode::new("Selector", EBTCompositeKind::Selector),
        }
    }
}

impl UBTComposite_Selector {
    /// Advance to the next child while prior children fail.
    pub fn get_next_child(&self, prev_child: i32, last_result: EBTNodeResult) -> i32 {
        self.base.get_next_child_handler(prev_child, last_result)
    }
}
