use ue_core::transform::FVector;

/// AI request priority level matching UE 6 EAIRequestPriority.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum EAIRequestPriority {
    SoftScript = 0,
    #[default]
    Logic = 1,
    HardScript = 2,
    Reaction = 3,
    Ultimate = 4,
}

/// Attitude between two generic teams matching UE 6 ETeamAttitude.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ETeamAttitude {
    Friendly = 0,
    #[default]
    Neutral = 1,
    Hostile = 2,
}

/// Team identifier byte (`255` = no team) matching UE 6 FGenericTeamId.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FGenericTeamId(pub u8);

impl Default for FGenericTeamId {
    /// Default team ID is `NO_TEAM` (`255`).
    fn default() -> Self {
        Self::NO_TEAM
    }
}

impl FGenericTeamId {
    pub const NO_TEAM: Self = Self(255);

    /// Default attitude solver matching UE 6 FGenericTeamId::DefaultAttitudeSolver.
    pub fn get_attitude(a: Self, b: Self) -> ETeamAttitude {
        if a == Self::NO_TEAM || b == Self::NO_TEAM {
            ETeamAttitude::Neutral
        } else if a == b {
            ETeamAttitude::Friendly
        } else {
            ETeamAttitude::Hostile
        }
    }
}

/// Unique request handle for AI movement and queries matching UE 6 FAIRequestID.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FAIRequestID(pub u32);

impl FAIRequestID {
    pub const INVALID: Self = Self(0);
    pub const CURRENT_REQUEST: Self = Self(u32::MAX);

    /// Return true when this request ID is non-zero.
    pub fn is_valid(self) -> bool {
        self.0 != 0
    }
}

/// Priority-layered resource lock bitmask with optional reference counting matching UE 6 FAIResourceLock.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FAIResourceLock {
    pub locks: u8,
    pub use_resource_lock_count: bool,
    pub resource_lock_count: [u8; 8],
}

impl FAIResourceLock {
    /// Acquire lock at `priority`.
    pub fn set_lock(&mut self, priority: EAIRequestPriority) {
        let idx = priority as usize;
        if self.use_resource_lock_count {
            self.resource_lock_count[idx] = self.resource_lock_count[idx].saturating_add(1);
        }
        self.locks |= 1u8 << idx;
    }

    /// Release lock at `priority`.
    pub fn clear_lock(&mut self, priority: EAIRequestPriority) {
        let idx = priority as usize;
        if self.use_resource_lock_count {
            self.resource_lock_count[idx] = self.resource_lock_count[idx].saturating_sub(1);
            if self.resource_lock_count[idx] == 0 {
                self.locks &= !(1u8 << idx);
            }
        } else {
            self.locks &= !(1u8 << idx);
        }
    }

    /// Return true when any priority lock bit is active.
    pub fn is_locked(&self) -> bool {
        self.locks != 0
    }

    /// Return true when `priority` is currently locked.
    pub fn is_locked_by(&self, priority: EAIRequestPriority) -> bool {
        (self.locks & (1u8 << (priority as usize))) != 0
    }

    /// Clear all locks and reset lock counters.
    pub fn force_clear_all_locks(&mut self) {
        self.locks = 0;
        self.resource_lock_count = [0; 8];
    }

    /// Switch reference-counted mode and clear existing locks matching UE 6 SetUseResourceLockCount.
    pub fn set_use_resource_lock_count(&mut self, enabled: bool) {
        self.use_resource_lock_count = enabled;
        self.force_clear_all_locks();
    }
}

/// Movement goal descriptor matching UE 6 FAIMoveRequest.
#[derive(Debug, Clone, PartialEq)]
pub struct FAIMoveRequest {
    pub goal_actor_id: Option<u64>,
    pub goal_location: FVector,
    pub acceptance_radius: f32,
    pub stop_on_overlap: bool,
    pub allow_partial_path: bool,
    pub use_pathfinding: bool,
    pub project_goal_on_navigation: bool,
    pub can_strafe: bool,
    pub reach_test_includes_agent_radius: bool,
    pub reach_test_includes_goal_radius: bool,
}

impl Default for FAIMoveRequest {
    /// Construct a default AI move request with UE 6 defaults.
    fn default() -> Self {
        Self {
            goal_actor_id: None,
            goal_location: [0.0; 3],
            acceptance_radius: -1.0,
            stop_on_overlap: true,
            allow_partial_path: true,
            use_pathfinding: true,
            project_goal_on_navigation: true,
            can_strafe: false,
            reach_test_includes_agent_radius: true,
            reach_test_includes_goal_radius: true,
        }
    }
}

impl FAIMoveRequest {
    /// Construct a move request targeting a world-space `location`.
    pub fn to_location(location: FVector) -> Self {
        Self {
            goal_location: location,
            ..Self::default()
        }
    }

    /// Construct a move request pursuing `actor_id`.
    pub fn to_actor(actor_id: u64) -> Self {
        Self {
            goal_actor_id: Some(actor_id),
            ..Self::default()
        }
    }

    /// Return true when either a goal actor or finite goal location is specified.
    pub fn is_valid(&self) -> bool {
        self.goal_actor_id.is_some() || self.goal_location.iter().all(|c| c.is_finite())
    }
}
