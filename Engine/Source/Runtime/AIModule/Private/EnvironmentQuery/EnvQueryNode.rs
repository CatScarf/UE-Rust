/// Base EQS node metadata matching UE 6 UEnvQueryNode.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UEnvQueryNode {
    pub ver_num: i32,
    pub node_name: String,
}

impl UEnvQueryNode {
    /// Create a named EQS node at version 0.
    pub fn new(node_name: impl Into<String>) -> Self {
        Self {
            ver_num: 0,
            node_name: node_name.into(),
        }
    }

    /// Return short node description title.
    pub fn get_description_title(&self) -> &str {
        &self.node_name
    }
}
