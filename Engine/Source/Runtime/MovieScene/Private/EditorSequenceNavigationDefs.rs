/// Navigation tool item descriptor matching UE 6 FNavigationToolViewModelId.
#[derive(Debug, Default, Clone, PartialEq, Eq, Hash)]
pub struct FNavigationToolSerializedTreeNode {
    pub local_id: String,
    pub children: Vec<FNavigationToolSerializedTreeNode>,
    pub is_expanded: bool,
}

/// Editor sequence navigation preset configuration matching UE 6 EditorSequenceNavigationDefs.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FEditorSequenceNavigationDefs {
    pub root_nodes: Vec<FNavigationToolSerializedTreeNode>,
}
