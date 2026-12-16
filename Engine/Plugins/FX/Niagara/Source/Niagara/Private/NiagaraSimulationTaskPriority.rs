/// Number of tick groups in `ETickingGroup` (`TG_MAX`).
pub const NIAGARA_TICKING_GROUP_MAX: usize = 8;

/// UE engine ticking groups mapped by `NiagaraSimulationTaskPriority`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(usize)]
pub enum ENiagaraTickingGroup {
    #[default]
    PrePhysics = 0,
    StartPhysics = 1,
    DuringPhysics = 2,
    EndPhysics = 3,
    PostPhysics = 4,
    PostUpdateWork = 5,
    LastDemotable = 6,
    NewlySpawned = 7,
}

impl ENiagaraTickingGroup {
    /// Parse a UE ticking group name string (`TG_*`).
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim() {
            "TG_PrePhysics" => Some(Self::PrePhysics),
            "TG_StartPhysics" => Some(Self::StartPhysics),
            "TG_DuringPhysics" => Some(Self::DuringPhysics),
            "TG_EndPhysics" => Some(Self::EndPhysics),
            "TG_PostPhysics" => Some(Self::PostPhysics),
            "TG_PostUpdateWork" => Some(Self::PostUpdateWork),
            "TG_LastDemotable" => Some(Self::LastDemotable),
            "TG_NewlySpawned" => Some(Self::NewlySpawned),
            _ => None,
        }
    }

    /// Return canonical UE ticking group name string.
    pub fn name(self) -> &'static str {
        match self {
            Self::PrePhysics => "TG_PrePhysics",
            Self::StartPhysics => "TG_StartPhysics",
            Self::DuringPhysics => "TG_DuringPhysics",
            Self::EndPhysics => "TG_EndPhysics",
            Self::PostPhysics => "TG_PostPhysics",
            Self::PostUpdateWork => "TG_PostUpdateWork",
            Self::LastDemotable => "TG_LastDemotable",
            Self::NewlySpawned => "TG_NewlySpawned",
        }
    }
}

/// Thread priority bucket matching `ENamedThreads` thread priorities.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ETaskThreadPriority {
    High = 0,
    Normal = 1,
    Background = 2,
}

/// Task priority bucket within a thread pool matching `ENamedThreads` task priorities.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ETaskPriorityLevel {
    High = 0,
    Normal = 1,
}

/// Resolved task dispatch priority matching `FAutoConsoleTaskPriority` entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FNiagaraTaskPrioritySpec {
    pub thread_priority: ETaskThreadPriority,
    pub task_priority: ETaskPriorityLevel,
}

/// Static table matching `GTaskPriorities` in `NiagaraSimulationTaskPriority.cpp`.
pub const NIAGARA_TASK_PRIORITIES: [FNiagaraTaskPrioritySpec; 4] = [
    FNiagaraTaskPrioritySpec {
        thread_priority: ETaskThreadPriority::High,
        task_priority: ETaskPriorityLevel::High,
    },
    FNiagaraTaskPrioritySpec {
        thread_priority: ETaskThreadPriority::High,
        task_priority: ETaskPriorityLevel::Normal,
    },
    FNiagaraTaskPrioritySpec {
        thread_priority: ETaskThreadPriority::Normal,
        task_priority: ETaskPriorityLevel::High,
    },
    FNiagaraTaskPrioritySpec {
        thread_priority: ETaskThreadPriority::Background,
        task_priority: ETaskPriorityLevel::Normal,
    },
];

/// Stateful configuration table mirroring `NiagaraSimulationTaskPriority` globals and CVars.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FNiagaraSimulationTaskPriorityConfig {
    pub perf_capture_priority: i32,
    pub post_actor_tick_priority: i32,
    pub none_overlapping_priority: i32,
    pub tick_group_priorities: [i32; NIAGARA_TICKING_GROUP_MAX],
    pub initialized: bool,
}

impl Default for FNiagaraSimulationTaskPriorityConfig {
    /// Construct uninitialized defaults matching UE `NiagaraSimulationTaskPriority` CVar initial values.
    fn default() -> Self {
        Self {
            perf_capture_priority: 1,
            post_actor_tick_priority: 1,
            none_overlapping_priority: 1,
            tick_group_priorities: [0; NIAGARA_TICKING_GROUP_MAX],
            initialized: false,
        }
    }
}

impl FNiagaraSimulationTaskPriorityConfig {
    /// Initialize all tick group priorities to 1 once matching `NiagaraSimulationTaskPriority::Initialize`.
    pub fn initialize(&mut self) {
        if self.initialized {
            return;
        }
        self.initialized = true;
        self.tick_group_priorities = [1; NIAGARA_TICKING_GROUP_MAX];
    }

    /// Parse comma-separated `TG_Name:Priority` CVar string matching `UpdateTickGroupPriorities`.
    pub fn update_tick_group_priorities(&mut self, config_str: &str) {
        self.initialize();
        let max_pri = (NIAGARA_TASK_PRIORITIES.len() - 1) as i32;
        for pair in config_str.split(',') {
            let Some((tg_name, pri_str)) = pair.split_once(':') else {
                continue;
            };
            if let Some(tg) = ENiagaraTickingGroup::from_name(tg_name) {
                let raw_pri = pri_str.trim().parse::<i32>().unwrap_or(0);
                self.tick_group_priorities[tg as usize] = raw_pri.clamp(0, max_pri);
            }
        }
    }

    /// Apply preset test sets 0..=3 matching `fx.Niagara.TaskPriorities.RunTest`.
    pub fn apply_test_preset(&mut self, test_set: i32) {
        match test_set {
            0 => {
                self.post_actor_tick_priority = 1;
                self.tick_group_priorities = [2; NIAGARA_TICKING_GROUP_MAX];
            }
            1 => {
                self.post_actor_tick_priority = 1;
                self.tick_group_priorities[ENiagaraTickingGroup::PrePhysics as usize] = 2;
                self.tick_group_priorities[ENiagaraTickingGroup::StartPhysics as usize] = 2;
                self.tick_group_priorities[ENiagaraTickingGroup::DuringPhysics as usize] = 2;
            }
            2 => {
                self.post_actor_tick_priority = 0;
                self.tick_group_priorities[ENiagaraTickingGroup::PrePhysics as usize] = 2;
                self.tick_group_priorities[ENiagaraTickingGroup::StartPhysics as usize] = 2;
                self.tick_group_priorities[ENiagaraTickingGroup::DuringPhysics as usize] = 2;
            }
            3 => {
                self.post_actor_tick_priority = 0;
                self.tick_group_priorities[ENiagaraTickingGroup::PrePhysics as usize] = 2;
                self.tick_group_priorities[ENiagaraTickingGroup::StartPhysics as usize] = 2;
                self.tick_group_priorities[ENiagaraTickingGroup::DuringPhysics as usize] = 2;
                self.tick_group_priorities[ENiagaraTickingGroup::LastDemotable as usize] = 0;
            }
            _ => {}
        }
    }

    /// Resolve post-actor-tick priority matching `GetPostActorTickPriority`.
    pub fn get_post_actor_tick_priority(&self) -> FNiagaraTaskPrioritySpec {
        let max_pri = (NIAGARA_TASK_PRIORITIES.len() - 1) as i32;
        let idx = self.post_actor_tick_priority.clamp(0, max_pri) as usize;
        NIAGARA_TASK_PRIORITIES[idx]
    }

    /// Resolve tick-group priority matching `GetTickGroupPriority`.
    pub fn get_tick_group_priority(
        &self,
        tick_group: ENiagaraTickingGroup,
        can_overlap_tick_groups: bool,
        gathering_perf_stats: bool,
    ) -> FNiagaraTaskPrioritySpec {
        let max_pri = (NIAGARA_TASK_PRIORITIES.len() - 1) as i32;
        let mut priority = if self.perf_capture_priority >= 0 && gathering_perf_stats {
            self.perf_capture_priority
        } else {
            let tg_idx = (tick_group as usize).min(NIAGARA_TICKING_GROUP_MAX - 1);
            self.tick_group_priorities[tg_idx]
        };
        if !can_overlap_tick_groups && self.none_overlapping_priority >= 0 {
            priority = self.none_overlapping_priority;
        }
        NIAGARA_TASK_PRIORITIES[priority.clamp(0, max_pri) as usize]
    }

    /// Format diagnostic dump lines matching `fx.Niagara.TaskPriorities.Dump`.
    pub fn dump_priorities(&self) -> Vec<String> {
        let mut lines = vec!["=== Niagara Task Priorities".to_string()];
        let post = self.get_post_actor_tick_priority();
        lines.push(format!(
            "PostActorTickPriority = {} = Thread Priority({}) Task Priority({})",
            self.post_actor_tick_priority, post.thread_priority as u8, post.task_priority as u8
        ));
        let groups = [
            ENiagaraTickingGroup::PrePhysics,
            ENiagaraTickingGroup::StartPhysics,
            ENiagaraTickingGroup::DuringPhysics,
            ENiagaraTickingGroup::EndPhysics,
            ENiagaraTickingGroup::PostPhysics,
            ENiagaraTickingGroup::PostUpdateWork,
            ENiagaraTickingGroup::LastDemotable,
            ENiagaraTickingGroup::NewlySpawned,
        ];
        for (i, group) in groups.iter().enumerate() {
            let spec = self.get_tick_group_priority(*group, true, false);
            lines.push(format!(
                "{} = {} = Thread Priority({}) Task Priority({})",
                group.name(),
                self.tick_group_priorities[i],
                spec.thread_priority as u8,
                spec.task_priority as u8
            ));
        }
        lines
    }
}
