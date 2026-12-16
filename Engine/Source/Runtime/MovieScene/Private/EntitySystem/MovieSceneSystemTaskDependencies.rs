use crate::i_movie_scene_task_scheduler::FTaskID;
use crate::movie_scene_entity_ids::FComponentTypeID;
use std::collections::HashMap;

/// Component read/write hazard tracker generating task dependencies matching UE 6 FSystemTaskPrerequisites.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FSystemTaskPrerequisites {
    pub last_writers: HashMap<FComponentTypeID, FTaskID>,
    pub readers: HashMap<FComponentTypeID, Vec<FTaskID>>,
}

impl FSystemTaskPrerequisites {
    /// Record that `task` writes `comp` and return prerequisite tasks that must finish first.
    pub fn record_write(&mut self, comp: FComponentTypeID, task: FTaskID) -> Vec<FTaskID> {
        let mut deps = self.readers.remove(&comp).unwrap_or_default();
        if let Some(prev_writer) = self.last_writers.insert(comp, task)
            && !deps.contains(&prev_writer)
        {
            deps.push(prev_writer);
        }
        deps
    }

    /// Record that `task` reads `comp` and return the prior writer task, if any.
    pub fn record_read(&mut self, comp: FComponentTypeID, task: FTaskID) -> Option<FTaskID> {
        self.readers.entry(comp).or_default().push(task);
        self.last_writers.get(&comp).copied()
    }
}
