/// Behavior tree lifecycle telemetry event matching UE 6 FBehaviorTreeDelegates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FBehaviorTreeEvent {
    TreeStarted {
        owner_actor_id: u64,
        tree_name: String,
    },
    TreeStopped {
        owner_actor_id: u64,
        tree_name: String,
    },
    ExecutionFinished {
        owner_actor_id: u64,
        succeeded: bool,
    },
}

/// Lightweight event sink matching UE 6 FBehaviorTreeDelegates.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FBehaviorTreeDelegates {
    pub recorded_events: Vec<FBehaviorTreeEvent>,
}

impl FBehaviorTreeDelegates {
    /// Broadcast tree start notification.
    pub fn broadcast_tree_started(&mut self, owner_actor_id: u64, tree_name: impl Into<String>) {
        self.recorded_events.push(FBehaviorTreeEvent::TreeStarted {
            owner_actor_id,
            tree_name: tree_name.into(),
        });
    }

    /// Broadcast tree stop notification.
    pub fn broadcast_tree_stopped(&mut self, owner_actor_id: u64, tree_name: impl Into<String>) {
        self.recorded_events.push(FBehaviorTreeEvent::TreeStopped {
            owner_actor_id,
            tree_name: tree_name.into(),
        });
    }
}
