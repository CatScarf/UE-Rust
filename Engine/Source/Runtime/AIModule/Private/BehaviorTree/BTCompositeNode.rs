use crate::behavior_tree_types::{EBTNodeResult, bt_special_child};
use crate::bt_decorator::UBTDecorator;
use crate::bt_node::UBTNode;
use crate::bt_service::UBTService;

/// Child branch descriptor attached to a composite node matching UE 6 FBTCompositeChild.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FBTCompositeChild {
    pub child_composite_idx: Option<usize>,
    pub child_task_idx: Option<usize>,
    pub decorators: Vec<UBTDecorator>,
}

/// Per-instance runtime memory for a composite node matching UE 6 FBTCompositeMemory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FBTCompositeMemory {
    pub current_child: i32,
    pub override_child: i32,
}

impl Default for FBTCompositeMemory {
    /// Initialize composite memory to uninitialized child sentinel.
    fn default() -> Self {
        Self {
            current_child: bt_special_child::NOT_INITIALIZED,
            override_child: bt_special_child::NOT_INITIALIZED,
        }
    }
}

/// Composite control-flow kind.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EBTCompositeKind {
    #[default]
    Selector = 0,
    Sequence = 1,
    SimpleParallel = 2,
}

/// Base composite control-flow node matching UE 6 UBTCompositeNode.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UBTCompositeNode {
    pub base: UBTNode,
    pub kind: EBTCompositeKind,
    pub children: Vec<FBTCompositeChild>,
    pub services: Vec<UBTService>,
    pub apply_decorator_scope: bool,
    pub last_execution_index: u16,
}

impl UBTCompositeNode {
    /// Construct a composite node of the specified control-flow `kind`.
    pub fn new(name: impl Into<String>, kind: EBTCompositeKind) -> Self {
        Self {
            base: UBTNode::new(name),
            kind,
            ..Self::default()
        }
    }

    /// Advance to the next child index matching UE 6 Selector/Sequence/SimpleParallel rules.
    pub fn get_next_child_handler(&self, prev_child: i32, last_result: EBTNodeResult) -> i32 {
        let num_children = self.children.len() as i32;
        if num_children == 0 {
            return bt_special_child::RETURN_TO_PARENT;
        }
        match self.kind {
            EBTCompositeKind::Selector => {
                if prev_child == bt_special_child::NOT_INITIALIZED {
                    0
                } else if last_result == EBTNodeResult::Failed && (prev_child + 1) < num_children {
                    prev_child + 1
                } else {
                    bt_special_child::RETURN_TO_PARENT
                }
            }
            EBTCompositeKind::Sequence => {
                if prev_child == bt_special_child::NOT_INITIALIZED {
                    0
                } else if last_result == EBTNodeResult::Succeeded && (prev_child + 1) < num_children
                {
                    prev_child + 1
                } else {
                    bt_special_child::RETURN_TO_PARENT
                }
            }
            EBTCompositeKind::SimpleParallel => {
                if prev_child == bt_special_child::NOT_INITIALIZED {
                    0
                } else {
                    bt_special_child::RETURN_TO_PARENT
                }
            }
        }
    }
}
