use crate::behavior_tree::UBehaviorTree;
use std::collections::HashMap;

/// Loaded template entry cached by the manager matching UE 6 FBehaviorTreeTemplateInfo.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FBehaviorTreeTemplateInfo {
    pub asset_name: String,
    pub template_tree: UBehaviorTree,
    pub instance_memory_size: usize,
}

/// World-scoped template cache and active tree tracker matching UE 6 UBehaviorTreeManager.
#[derive(Debug, Clone, PartialEq)]
pub struct UBehaviorTreeManager {
    pub max_debugger_steps: usize,
    pub loaded_templates: HashMap<String, FBehaviorTreeTemplateInfo>,
    pub active_component_ids: Vec<u64>,
}

impl Default for UBehaviorTreeManager {
    /// Initialize behavior tree manager with UE 6 default 100 debugger history steps.
    fn default() -> Self {
        Self {
            max_debugger_steps: 100,
            loaded_templates: HashMap::new(),
            active_component_ids: Vec::new(),
        }
    }
}

impl UBehaviorTreeManager {
    /// Register or fetch a cached behavior tree template by asset name.
    pub fn load_tree(&mut self, tree: UBehaviorTree) -> &FBehaviorTreeTemplateInfo {
        let key = tree.tree_name.clone();
        let mem_size = tree.composites.len() * 16 + tree.tasks.len() * 32;
        self.loaded_templates
            .entry(key.clone())
            .or_insert_with(|| FBehaviorTreeTemplateInfo {
                asset_name: key,
                template_tree: tree,
                instance_memory_size: mem_size,
            })
    }

    /// Track an active behavior tree component owner ID.
    pub fn add_active_component(&mut self, owner_id: u64) {
        if !self.active_component_ids.contains(&owner_id) {
            self.active_component_ids.push(owner_id);
        }
    }

    /// Untrack an active behavior tree component owner ID.
    pub fn remove_active_component(&mut self, owner_id: u64) {
        self.active_component_ids.retain(|&id| id != owner_id);
    }
}
