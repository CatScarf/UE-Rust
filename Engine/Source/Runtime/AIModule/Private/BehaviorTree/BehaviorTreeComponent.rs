use crate::behavior_tree::UBehaviorTree;
use crate::behavior_tree_types::{EBTExecutionMode, EBTNodeResult, EBTStopMode, bt_special_child};
use crate::blackboard_component::UBlackboardComponent;
use crate::bt_composite_node::FBTCompositeMemory;
use std::collections::HashMap;

/// Active behavior tree stack frame matching UE 6 FBehaviorTreeInstance.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FBehaviorTreeInstance {
    pub tree: UBehaviorTree,
    pub active_composite_idx: usize,
    pub active_task_idx: Option<usize>,
    pub composite_memory: Vec<FBTCompositeMemory>,
}

/// Live behavior tree execution engine matching UE 6 UBehaviorTreeComponent.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UBehaviorTreeComponent {
    pub owner_actor_id: u64,
    pub is_running: bool,
    pub is_paused: bool,
    pub execution_mode: EBTExecutionMode,
    pub instance_stack: Vec<FBehaviorTreeInstance>,
    pub dynamic_subtrees: HashMap<String, UBehaviorTree>,
    pub cooldown_end_times: HashMap<String, f64>,
    pub current_time: f64,
    pub last_result: EBTNodeResult,
}

impl UBehaviorTreeComponent {
    /// Start executing `tree` in `mode` and initialize its composite memory stack.
    pub fn start_tree(&mut self, tree: UBehaviorTree, mode: EBTExecutionMode) {
        let comp_count = tree.composites.len();
        self.instance_stack.clear();
        self.instance_stack.push(FBehaviorTreeInstance {
            tree,
            active_composite_idx: 0,
            active_task_idx: None,
            composite_memory: vec![FBTCompositeMemory::default(); comp_count],
        });
        self.execution_mode = mode;
        self.is_running = true;
        self.is_paused = false;
        self.last_result = EBTNodeResult::InProgress;
    }

    /// Stop executing the active behavior tree.
    pub fn stop_tree(&mut self, _stop_mode: EBTStopMode) {
        self.is_running = false;
        self.instance_stack.clear();
        self.last_result = EBTNodeResult::Aborted;
    }

    /// Pause tree ticking without tearing down instance state.
    pub fn pause_logic(&mut self) {
        self.is_paused = true;
    }

    /// Resume tree ticking after a pause.
    pub fn resume_logic(&mut self) {
        self.is_paused = false;
    }

    /// Bind a dynamic subtree asset to `injection_tag`.
    pub fn set_dynamic_subtree(
        &mut self,
        injection_tag: impl Into<String>,
        subtree: UBehaviorTree,
    ) {
        self.dynamic_subtrees.insert(injection_tag.into(), subtree);
    }

    /// Set or extend a tag-based cooldown timer matching UE 6 AddCooldownTagDuration.
    pub fn add_cooldown_tag_duration(
        &mut self,
        tag: impl Into<String>,
        duration: f64,
        add_to_existing: bool,
    ) {
        let key = tag.into();
        let entry = self
            .cooldown_end_times
            .entry(key)
            .or_insert(self.current_time);
        if add_to_existing {
            *entry = (*entry).max(self.current_time) + duration;
        } else {
            *entry = self.current_time + duration;
        }
    }

    /// Return remaining cooldown duration in seconds for `tag` (`0.0` if expired).
    pub fn get_tag_cooldown_end_time(&self, tag: &str) -> f64 {
        self.cooldown_end_times.get(tag).copied().unwrap_or(0.0)
    }

    /// Advance active tree execution by one search/task step using caller task evaluator.
    pub fn tick_component<F>(
        &mut self,
        delta_seconds: f32,
        blackboard: &mut UBlackboardComponent,
        mut execute_task: F,
    ) -> EBTNodeResult
    where
        F: FnMut(usize, &mut UBlackboardComponent) -> EBTNodeResult,
    {
        self.current_time += delta_seconds as f64;
        if !self.is_running || self.is_paused {
            return self.last_result;
        }
        let Some(frame) = self.instance_stack.last_mut() else {
            self.is_running = false;
            return EBTNodeResult::Failed;
        };
        let Some(root) = frame.tree.composites.get(frame.active_composite_idx) else {
            self.is_running = false;
            return EBTNodeResult::Failed;
        };
        let mem = &mut frame.composite_memory[frame.active_composite_idx];
        let next = root.get_next_child_handler(mem.current_child, self.last_result);
        if next == bt_special_child::RETURN_TO_PARENT {
            if self.execution_mode == EBTExecutionMode::Looped {
                mem.current_child = bt_special_child::NOT_INITIALIZED;
            } else {
                self.is_running = false;
            }
            return self.last_result;
        }
        mem.current_child = next;
        if let Some(child) = root.children.get(next as usize)
            && let Some(task_idx) = child.child_task_idx
        {
            frame.active_task_idx = Some(task_idx);
            self.last_result = execute_task(task_idx, blackboard);
        }
        self.last_result
    }
}
