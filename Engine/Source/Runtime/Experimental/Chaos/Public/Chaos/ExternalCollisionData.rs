use ue_core::transform::{FQuat, FVector};

use crate::bounding_volume::FAABB3;

/// Dispatcher ownership flags for physics events.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventEmitterFlag {
    EmptyDispatcher = 0,
    OwnDispatcher = 1,
    GlobalDispatcher = 2,
    BothDispatcher = 3,
}

/// Base emitter flag stored on physics event structs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FBaseEventFlag {
    pub emitter_flag: EventEmitterFlag,
}

impl Default for FBaseEventFlag {
    /// Construct a flag owned by the local dispatcher.
    fn default() -> Self {
        Self {
            emitter_flag: EventEmitterFlag::OwnDispatcher,
        }
    }
}

impl FBaseEventFlag {
    /// Compute the combined emitter flag from local and global requests.
    pub fn compute_emitter_flag(local_emitter: bool, global_emitter: bool) -> EventEmitterFlag {
        match (local_emitter, global_emitter) {
            (true, true) => EventEmitterFlag::BothDispatcher,
            (true, false) => EventEmitterFlag::OwnDispatcher,
            (false, true) => EventEmitterFlag::GlobalDispatcher,
            (false, false) => EventEmitterFlag::EmptyDispatcher,
        }
    }

    /// Set the emitter flag from local and global requests.
    pub fn set_emitter_flag(&mut self, local_emitter: bool, global_emitter: bool) {
        self.emitter_flag = Self::compute_emitter_flag(local_emitter, global_emitter);
    }
}

/// Collision event data passed from the solver to game systems.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FCollidingData {
    pub location: FVector,
    pub accumulated_impulse: FVector,
    pub normal: FVector,
    pub velocity1: FVector,
    pub velocity2: FVector,
    pub delta_velocity1: FVector,
    pub delta_velocity2: FVector,
    pub angular_velocity1: FVector,
    pub angular_velocity2: FVector,
    pub mass1: f64,
    pub mass2: f64,
    pub penetration_depth: f64,
    pub mat1: Option<usize>,
    pub mat2: Option<usize>,
    pub b_probe: bool,
    pub proxy1: Option<usize>,
    pub proxy2: Option<usize>,
    pub shape_index1: i32,
    pub shape_index2: i32,
    pub solver_time: f64,
}

impl Default for FCollidingData {
    /// Construct empty collision event data.
    fn default() -> Self {
        Self {
            location: [0.; 3],
            accumulated_impulse: [0.; 3],
            normal: [0.; 3],
            velocity1: [0.; 3],
            velocity2: [0.; 3],
            delta_velocity1: [0.; 3],
            delta_velocity2: [0.; 3],
            angular_velocity1: [0.; 3],
            angular_velocity2: [0.; 3],
            mass1: 0.,
            mass2: 0.,
            penetration_depth: 0.,
            mat1: None,
            mat2: None,
            b_probe: false,
            proxy1: None,
            proxy2: None,
            shape_index1: -1,
            shape_index2: -1,
            solver_time: 0.,
        }
    }
}

/// Breaking event data passed from the solver to subsystems.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FBreakingData {
    pub base: FBaseEventFlag,
    pub proxy: Option<usize>,
    pub location: FVector,
    pub orientation: FQuat,
    pub velocity: FVector,
    pub angular_velocity: FVector,
    pub mass: f64,
    pub bounding_box: FAABB3,
    pub transform_group_index: i32,
    pub b_from_crumble: bool,
}

impl Default for FBreakingData {
    /// Construct default breaking event data.
    fn default() -> Self {
        Self {
            base: FBaseEventFlag::default(),
            proxy: None,
            location: [0.; 3],
            orientation: FQuat([0., 0., 0., 1.]),
            velocity: [0.; 3],
            angular_velocity: [0.; 3],
            mass: 0.,
            bounding_box: FAABB3::new([0.; 3], [0.; 3]),
            transform_group_index: -1,
            b_from_crumble: false,
        }
    }
}

/// Sleeping/wake event data for one physics proxy.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FSleepingData {
    pub proxy: Option<usize>,
    pub sleeping: bool,
}

impl Default for FSleepingData {
    /// Construct a sleeping event with no proxy assigned.
    fn default() -> Self {
        Self {
            proxy: None,
            sleeping: true,
        }
    }
}

/// Removal event data passed from the solver to subsystems.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FRemovalData {
    pub location: FVector,
    pub mass: f64,
    pub proxy: Option<usize>,
    pub bounding_box: FAABB3,
}

impl Default for FRemovalData {
    /// Construct default removal event data.
    fn default() -> Self {
        Self {
            location: [0.; 3],
            mass: 0.,
            proxy: None,
            bounding_box: FAABB3::new([0.; 3], [0.; 3]),
        }
    }
}
