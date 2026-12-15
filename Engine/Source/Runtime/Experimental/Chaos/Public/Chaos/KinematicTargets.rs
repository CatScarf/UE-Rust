use ue_core::transform::{FQuat, FTransform, FVector};

/// Integration mode of a kinematic particle target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EKinematicTargetMode {
    None,
    Reset,
    Position,
    Velocity,
}

/// Kinematic target transform and integration mode.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FKinematicTarget {
    pub rotation: FQuat,
    pub position: FVector,
    pub mode: EKinematicTargetMode,
}

impl Default for FKinematicTarget {
    /// Construct an unset kinematic target at the origin.
    fn default() -> Self {
        Self {
            rotation: FQuat([0., 0., 0., 1.]),
            position: [0.; 3],
            mode: EKinematicTargetMode::None,
        }
    }
}

impl FKinematicTarget {
    /// Construct a position target from a transform.
    pub fn make_position_target(transform: &FTransform) -> Self {
        Self {
            rotation: transform.rotation,
            position: transform.translation,
            mode: EKinematicTargetMode::Position,
        }
    }

    /// Construct a position target from position and rotation values.
    pub fn new_position(position: FVector, rotation: FQuat) -> Self {
        Self {
            rotation,
            position,
            mode: EKinematicTargetMode::Position,
        }
    }

    /// Report whether a position or velocity target is active.
    pub fn is_set(&self) -> bool {
        matches!(
            self.mode,
            EKinematicTargetMode::Position | EKinematicTargetMode::Velocity
        )
    }

    /// Return the current kinematic target mode.
    pub fn get_mode(&self) -> EKinematicTargetMode {
        self.mode
    }

    /// Return the target transform.
    pub fn get_transform(&self) -> FTransform {
        FTransform {
            rotation: self.rotation,
            translation: self.position,
            scale: [1.; 3],
        }
    }

    /// Return the target position.
    pub fn get_position(&self) -> FVector {
        self.position
    }

    /// Return the target rotation.
    pub fn get_rotation(&self) -> FQuat {
        self.rotation
    }

    /// Clear the target back to the unset mode.
    pub fn clear(&mut self) {
        self.position = [0.; 3];
        self.rotation = FQuat([0., 0., 0., 1.]);
        self.mode = EKinematicTargetMode::None;
    }

    /// Set a position target from a rigid transform.
    pub fn set_target_mode(&mut self, transform: &FTransform) {
        self.position = transform.translation;
        self.rotation = transform.rotation;
        self.mode = EKinematicTargetMode::Position;
    }

    /// Switch to velocity integration mode.
    pub fn set_velocity_mode(&mut self) {
        self.mode = EKinematicTargetMode::Velocity;
    }

    /// Replace the kinematic target mode.
    pub fn set_mode(&mut self, mode: EKinematicTargetMode) {
        self.mode = mode;
    }

    /// Report whether two targets are exactly equal.
    pub fn is_equal(&self, other: &Self) -> bool {
        self.position == other.position
            && self.rotation == other.rotation
            && self.mode == other.mode
    }

    /// Report whether two targets are equal within a tolerance.
    pub fn is_nearly_equal(&self, other: &Self, leniency: f64) -> bool {
        self.mode == other.mode
            && (0..3).all(|axis| (self.position[axis] - other.position[axis]).abs() <= leniency)
            && (0..4).all(|axis| (self.rotation.0[axis] - other.rotation.0[axis]).abs() <= leniency)
    }

    /// Copy position, rotation and mode from another target.
    pub fn copy_from(&mut self, other: &Self) {
        *self = *other;
    }
}
