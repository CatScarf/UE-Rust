use crate::i_movie_scene_task_scheduler::{FTaskID, IEntitySystemScheduler};
use std::collections::VecDeque;

/// Scheduled task node matching UE 6 FEntitySystemScheduler task entry.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FScheduledTaskNode {
    pub id: FTaskID,
    pub name: String,
    pub subsequents: Vec<FTaskID>,
    pub in_degree: usize,
}

/// Topological DAG task scheduler matching UE 6 FEntitySystemScheduler.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FEntitySystemScheduler {
    pub tasks: Vec<FScheduledTaskNode>,
}

impl FEntitySystemScheduler {
    /// Compute Kahn topological execution order of scheduled tasks.
    pub fn topological_order(&self) -> Vec<FTaskID> {
        let mut in_deg: Vec<usize> = self.tasks.iter().map(|t| t.in_degree).collect();
        let mut queue: VecDeque<usize> = in_deg
            .iter()
            .enumerate()
            .filter(|&(_, &d)| d == 0)
            .map(|(i, _)| i)
            .collect();
        let mut order = Vec::with_capacity(self.tasks.len());
        while let Some(idx) = queue.pop_front() {
            order.push(self.tasks[idx].id);
            for &sub in &self.tasks[idx].subsequents {
                let si = sub.0 as usize;
                if si < in_deg.len() && in_deg[si] > 0 {
                    in_deg[si] -= 1;
                    if in_deg[si] == 0 {
                        queue.push_back(si);
                    }
                }
            }
        }
        order
    }
}

impl IEntitySystemScheduler for FEntitySystemScheduler {
    /// Register a task node and return its FTaskID.
    fn add_task(&mut self, name: &str) -> FTaskID {
        let id = FTaskID(self.tasks.len() as u32);
        self.tasks.push(FScheduledTaskNode {
            id,
            name: name.to_string(),
            subsequents: Vec::new(),
            in_degree: 0,
        });
        id
    }

    /// Add directed dependency `prerequisite -> subsequent`.
    fn add_prerequisite(&mut self, prerequisite: FTaskID, subsequent: FTaskID) {
        let p = prerequisite.0 as usize;
        let s = subsequent.0 as usize;
        if p < self.tasks.len() && s < self.tasks.len() && p != s {
            self.tasks[p].subsequents.push(subsequent);
            self.tasks[s].in_degree += 1;
        }
    }
}
