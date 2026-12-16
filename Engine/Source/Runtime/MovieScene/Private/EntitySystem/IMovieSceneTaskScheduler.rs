/// Compact ECS task handle matching UE 6 FTaskID.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct FTaskID(pub u32);

/// Task scheduling interface for Sequencer ECS systems matching UE 6 IEntitySystemScheduler.
pub trait IEntitySystemScheduler {
    /// Schedule a named task node and return its FTaskID.
    fn add_task(&mut self, name: &str) -> FTaskID;

    /// Enforce execution ordering `prerequisite` before `subsequent`.
    fn add_prerequisite(&mut self, prerequisite: FTaskID, subsequent: FTaskID);
}
