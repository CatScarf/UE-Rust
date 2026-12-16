use crate::tasks_ai_task::UAITask;

/// Async EQS query execution task matching UE 6 UAITask_RunEQS.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UAITask_RunEQS {
    pub base: UAITask,
    pub query_name: String,
    pub query_id: i32,
}

impl UAITask_RunEQS {
    /// Construct a RunEQS task targeting `query_name`.
    pub fn for_query(owner_controller_id: u64, query_name: impl Into<String>) -> Self {
        Self {
            base: UAITask {
                owner_controller_id,
                ..UAITask::default()
            },
            query_name: query_name.into(),
            query_id: -1,
        }
    }
}
