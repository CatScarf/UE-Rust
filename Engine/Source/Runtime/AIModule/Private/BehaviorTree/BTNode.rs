/// Base metadata shared by every behavior tree node matching UE 6 UBTNode.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UBTNode {
    pub node_name: String,
    pub execution_index: u16,
    pub memory_offset: u16,
    pub tree_depth: u8,
    pub is_instanced: bool,
    pub is_injected: bool,
}

impl UBTNode {
    /// Create a named behavior tree node.
    pub fn new(node_name: impl Into<String>) -> Self {
        Self {
            node_name: node_name.into(),
            ..Self::default()
        }
    }

    /// Initialize flattened traversal indices matching UE 6 UBTNode::InitializeFromAsset.
    pub fn initialize_node(&mut self, execution_index: u16, memory_offset: u16, tree_depth: u8) {
        self.execution_index = execution_index;
        self.memory_offset = memory_offset;
        self.tree_depth = tree_depth;
    }

    /// Return the static or custom display name of this node.
    pub fn get_node_name(&self) -> &str {
        &self.node_name
    }
}
