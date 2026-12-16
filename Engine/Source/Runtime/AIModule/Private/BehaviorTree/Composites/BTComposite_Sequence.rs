use crate::behavior_tree_types::EBTNodeResult;
use crate::bt_composite_node::{EBTCompositeKind, UBTCompositeNode};

/// Left-to-right conjunction sequence composite matching UE 6 UBTComposite_Sequence.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UBTComposite_Sequence {
    pub base: UBTCompositeNode,
}

impl Default for UBTComposite_Sequence {
    /// Initialize sequence composite node.
    fn default() -> Self {
        Self {
            base: UBTCompositeNode::new("Sequence", EBTCompositeKind::Sequence),
        }
    }
}

impl UBTComposite_Sequence {
    /// Advance to the next child while prior children succeed.
    pub fn get_next_child(&self, prev_child: i32, last_result: EBTNodeResult) -> i32 {
        self.base.get_next_child_handler(prev_child, last_result)
    }
}
