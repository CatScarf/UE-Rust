use crate::blackboard_key::FBlackboardKey;

/// Special child index constants matching UE 6 BTSpecialChild.
pub mod bt_special_child {
    pub const NOT_INITIALIZED: i32 = -1;
    pub const RETURN_TO_PARENT: i32 = -2;
    pub const OWNED_BY_ROOT: u8 = u8::MAX;
}

/// Execution result of a behavior tree task or branch matching UE 6 EBTNodeResult.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EBTNodeResult {
    #[default]
    Succeeded = 0,
    Failed = 1,
    Aborted = 2,
    InProgress = 3,
}

/// Observer flow abort scope matching UE 6 EBTFlowAbortMode.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EBTFlowAbortMode {
    #[default]
    None = 0,
    LowerPriority = 1,
    SelfOnly = 2,
    Both = 3,
}

/// Behavior tree child abort policy matching UE 6 EBTStopMode.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EBTStopMode {
    #[default]
    Safe = 0,
    Forced = 1,
}

/// Behavior tree restart mode matching UE 6 EBTExecutionMode.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EBTExecutionMode {
    SingleRun = 0,
    #[default]
    Looped = 1,
}

/// Blackboard key reference selector stored on BT nodes matching UE 6 FBlackboardKeySelector.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FBlackboardKeySelector {
    pub selected_key_name: String,
    pub selected_key_id: FBlackboardKey,
    pub none_is_allowed_value: bool,
}

impl FBlackboardKeySelector {
    /// Construct a key selector referencing `key_name`.
    pub fn from_name(key_name: impl Into<String>) -> Self {
        Self {
            selected_key_name: key_name.into(),
            selected_key_id: FBlackboardKey::INVALID,
            none_is_allowed_value: false,
        }
    }

    /// Return true when a key name or valid key ID has been assigned.
    pub fn is_set(&self) -> bool {
        !self.selected_key_name.is_empty() || self.selected_key_id.is_valid()
    }
}

/// Execution position inside a flattened behavior tree matching UE 6 FBTNodeIndex.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FBTNodeIndex {
    pub instance_index: u16,
    pub execution_index: u16,
}

impl FBTNodeIndex {
    /// Return true when this node index precedes `other` in depth-first traversal order.
    pub fn takes_priority_over(self, other: Self) -> bool {
        self.instance_index < other.instance_index
            || (self.instance_index == other.instance_index
                && self.execution_index < other.execution_index)
    }
}
