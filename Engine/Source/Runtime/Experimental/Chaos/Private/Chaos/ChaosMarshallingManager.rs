/// Physics data marshalled from the game thread to the solver.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FPushPhysicsData {
    pub dirty_proxies: Vec<usize>,
    pub sim_commands: Vec<usize>,
    pub time: f64,
}

impl FPushPhysicsData {
    /// Clear all marshalled proxy and command data.
    pub fn reset(&mut self) {
        self.dirty_proxies.clear();
        self.sim_commands.clear();
        self.time = 0.;
    }

    /// Report whether this push payload contains any dirty proxies or commands.
    pub fn is_empty(&self) -> bool {
        self.dirty_proxies.is_empty() && self.sim_commands.is_empty()
    }
}

/// History buffer of marshalled physics commands.
#[derive(Clone, Debug, Default)]
pub struct FPushPhysicsDataHistory {
    frames: Vec<FPushPhysicsData>,
}

impl FPushPhysicsDataHistory {
    /// Append one completed push payload.
    pub fn push(&mut self, data: FPushPhysicsData) {
        self.frames.push(data);
        if self.frames.len() > 8 {
            self.frames.remove(0);
        }
    }

    /// Return the number of buffered frames.
    pub fn len(&self) -> usize {
        self.frames.len()
    }

    /// Report whether the history is empty.
    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    /// Borrow the most recent push payload.
    pub fn last(&self) -> Option<&FPushPhysicsData> {
        self.frames.last()
    }
}

/// Manager collecting dirty proxies and commands until they are consumed by the solver.
#[derive(Clone, Debug, Default)]
pub struct FChaosMarshallingManager {
    dirty_proxies: Vec<usize>,
    sim_commands: Vec<usize>,
    consumer_data: Option<FPushPhysicsData>,
    history: FPushPhysicsDataHistory,
}

impl FChaosMarshallingManager {
    /// Construct an empty marshalling manager.
    pub fn new() -> Self {
        Self::default()
    }

    /// Add one dirty proxy, rejecting duplicates.
    pub fn add_dirty_proxy(&mut self, proxy: usize) -> Result<(), String> {
        if self.dirty_proxies.contains(&proxy) {
            return Err(format!("Dirty proxy {proxy} is already queued"));
        }
        self.dirty_proxies.push(proxy);
        Ok(())
    }

    /// Remove one dirty proxy and report whether it was present.
    pub fn remove_dirty_proxy(&mut self, proxy: usize) -> bool {
        let before = self.dirty_proxies.len();
        self.dirty_proxies.retain(|value| *value != proxy);
        self.dirty_proxies.len() != before
    }

    /// Return the number of queued dirty proxies.
    pub fn num_dirty_proxies(&self) -> usize {
        self.dirty_proxies.len()
    }

    /// Queue one simulation command.
    pub fn add_sim_command(&mut self, command: usize) {
        self.sim_commands.push(command);
    }

    /// Clear all queued simulation commands.
    pub fn clear_sim_commands(&mut self) {
        self.sim_commands.clear();
    }

    /// Return the number of queued simulation commands.
    pub fn num_sim_commands(&self) -> usize {
        self.sim_commands.len()
    }

    /// Build a push payload, draining queued proxies and commands.
    pub fn build_push_data(&mut self, time: f64) -> FPushPhysicsData {
        let data = FPushPhysicsData {
            dirty_proxies: std::mem::take(&mut self.dirty_proxies),
            sim_commands: std::mem::take(&mut self.sim_commands),
            time,
        };
        self.history.push(data.clone());
        data
    }

    /// Store the payload currently owned by the solver consumer.
    pub fn set_consumer_data(&mut self, data: FPushPhysicsData) {
        self.consumer_data = Some(data);
    }

    /// Borrow the payload currently owned by the solver consumer.
    pub fn get_consumer_data(&self) -> Option<&FPushPhysicsData> {
        self.consumer_data.as_ref()
    }

    /// Borrow the push payload history.
    pub fn get_history(&self) -> &FPushPhysicsDataHistory {
        &self.history
    }

    /// Clear queued proxies, commands and consumer payload.
    pub fn reset(&mut self) {
        self.dirty_proxies.clear();
        self.sim_commands.clear();
        self.consumer_data = None;
        self.history = FPushPhysicsDataHistory::default();
    }
}
