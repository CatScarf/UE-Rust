use crate::bt_node::UBTNode;

/// Shared base for decorators and services attached to branches matching UE 6 UBTAuxiliaryNode.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UBTAuxiliaryNode {
    pub base: UBTNode,
    pub child_index: u8,
    pub notify_become_relevant: bool,
    pub notify_cease_relevant: bool,
    pub notify_tick: bool,
    pub tick_intervals: bool,
}

impl UBTAuxiliaryNode {
    /// Create a named auxiliary node attached to `child_index`.
    pub fn new(name: impl Into<String>, child_index: u8) -> Self {
        Self {
            base: UBTNode::new(name),
            child_index,
            ..Self::default()
        }
    }
}
