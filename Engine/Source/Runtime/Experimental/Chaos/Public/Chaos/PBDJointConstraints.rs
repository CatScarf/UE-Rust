use ue_core::transform::{FQuat, FTransform, FVector};

/// Joint motion mode for one degree of freedom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EJointMotionType {
    Free,
    Limited,
    Locked,
}

/// Force or acceleration mode used by soft constraints and drives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EJointForceMode {
    Acceleration,
    Force,
}

/// Plasticity behavior once a joint exceeds its violation threshold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EPlasticityType {
    Free,
    Shrink,
    Grow,
}

/// Angular constraint slot ordering used by the joint solver.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EJointAngularConstraintIndex {
    Twist,
    Swing2,
    Swing1,
}

/// Cylindrical joint linear constraint type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EJointCylindricalPositionConstraintType {
    Axial,
    Radial,
}

/// Joint constraint-space axes and helpers matching Chaos conventions.
pub struct FJointConstants;

impl FJointConstants {
    /// Return the constraint-space twist axis.
    pub fn twist_axis() -> FVector {
        [1., 0., 0.]
    }

    /// Return the constraint-space swing1 axis.
    pub fn swing1_axis() -> FVector {
        [0., 0., 1.]
    }

    /// Return the constraint-space swing2 axis.
    pub fn swing2_axis() -> FVector {
        [0., 1., 0.]
    }

    /// Return the local axis for one angular constraint slot.
    pub fn axis(constraint: EJointAngularConstraintIndex) -> FVector {
        match constraint {
            EJointAngularConstraintIndex::Twist => Self::twist_axis(),
            EJointAngularConstraintIndex::Swing1 => Self::swing1_axis(),
            EJointAngularConstraintIndex::Swing2 => Self::swing2_axis(),
        }
    }

    /// Return the local axis index for one angular constraint slot.
    pub fn axis_index(constraint: EJointAngularConstraintIndex) -> usize {
        match constraint {
            EJointAngularConstraintIndex::Twist => 0,
            EJointAngularConstraintIndex::Swing1 => 2,
            EJointAngularConstraintIndex::Swing2 => 1,
        }
    }
}

/// Complete settings for one six-degree-of-freedom PBD joint.
#[derive(Clone, Debug)]
pub struct FPBDJointSettings {
    pub connector_transforms: [FTransform; 2],
    pub stiffness: f64,
    pub linear_projection: f64,
    pub angular_projection: f64,
    pub shock_propagation: f64,
    pub teleport_distance: f64,
    pub teleport_angle: f64,
    pub parent_inv_mass_scale: f64,
    pub collision_enabled: bool,
    pub projection_enabled: bool,
    pub shock_propagation_enabled: bool,
    pub mass_conditioning_enabled: bool,
    pub use_linear_solver: bool,
    pub linear_motion_types: [EJointMotionType; 3],
    pub linear_limit: f64,
    pub angular_motion_types: [EJointMotionType; 3],
    pub angular_limits: FVector,
    pub soft_linear_limits_enabled: bool,
    pub soft_twist_limits_enabled: bool,
    pub soft_swing_limits_enabled: bool,
    pub linear_soft_force_mode: EJointForceMode,
    pub angular_soft_force_mode: EJointForceMode,
    pub soft_linear_stiffness: f64,
    pub soft_linear_damping: f64,
    pub soft_twist_stiffness: f64,
    pub soft_twist_damping: f64,
    pub soft_swing_stiffness: f64,
    pub soft_swing_damping: f64,
    pub linear_restitution: f64,
    pub twist_restitution: f64,
    pub swing_restitution: f64,
    pub linear_contact_distance: f64,
    pub twist_contact_distance: f64,
    pub swing_contact_distance: f64,
    pub linear_drive_position_target: FVector,
    pub linear_drive_velocity_target: FVector,
    pub linear_position_drive_enabled: [bool; 3],
    pub linear_velocity_drive_enabled: [bool; 3],
    pub linear_drive_force_mode: EJointForceMode,
    pub linear_drive_stiffness: FVector,
    pub linear_drive_damping: FVector,
    pub linear_drive_max_force: FVector,
    pub angular_drive_position_target: FQuat,
    pub angular_drive_velocity_target: FVector,
    pub angular_slerp_position_drive_enabled: bool,
    pub angular_slerp_velocity_drive_enabled: bool,
    pub angular_twist_position_drive_enabled: bool,
    pub angular_twist_velocity_drive_enabled: bool,
    pub angular_swing_position_drive_enabled: bool,
    pub angular_swing_velocity_drive_enabled: bool,
    pub angular_drive_force_mode: EJointForceMode,
    pub angular_drive_stiffness: FVector,
    pub angular_drive_damping: FVector,
    pub angular_drive_max_torque: FVector,
    pub linear_break_force: f64,
    pub linear_violation_callback_threshold: f64,
    pub linear_plasticity_limit: f64,
    pub linear_plasticity_type: EPlasticityType,
    pub linear_plasticity_initial_distance_squared: f64,
    pub angular_break_torque: f64,
    pub angular_violation_callback_threshold: f64,
    pub angular_plasticity_limit: f64,
    pub contact_transfer_scale: f64,
}

impl Default for FPBDJointSettings {
    /// Construct joint settings with all six degrees of freedom locked.
    fn default() -> Self {
        Self {
            connector_transforms: [FTransform::identity(), FTransform::identity()],
            stiffness: 1.,
            linear_projection: 1.,
            angular_projection: 1.,
            shock_propagation: 0.,
            teleport_distance: 0.,
            teleport_angle: 0.,
            parent_inv_mass_scale: 1.,
            collision_enabled: false,
            projection_enabled: true,
            shock_propagation_enabled: false,
            mass_conditioning_enabled: false,
            use_linear_solver: false,
            linear_motion_types: [EJointMotionType::Locked; 3],
            linear_limit: 0.,
            angular_motion_types: [EJointMotionType::Locked; 3],
            angular_limits: [0.; 3],
            soft_linear_limits_enabled: false,
            soft_twist_limits_enabled: false,
            soft_swing_limits_enabled: false,
            linear_soft_force_mode: EJointForceMode::Acceleration,
            angular_soft_force_mode: EJointForceMode::Acceleration,
            soft_linear_stiffness: 0.,
            soft_linear_damping: 0.,
            soft_twist_stiffness: 0.,
            soft_twist_damping: 0.,
            soft_swing_stiffness: 0.,
            soft_swing_damping: 0.,
            linear_restitution: 0.,
            twist_restitution: 0.,
            swing_restitution: 0.,
            linear_contact_distance: 0.,
            twist_contact_distance: 0.,
            swing_contact_distance: 0.,
            linear_drive_position_target: [0.; 3],
            linear_drive_velocity_target: [0.; 3],
            linear_position_drive_enabled: [false; 3],
            linear_velocity_drive_enabled: [false; 3],
            linear_drive_force_mode: EJointForceMode::Acceleration,
            linear_drive_stiffness: [0.; 3],
            linear_drive_damping: [0.; 3],
            linear_drive_max_force: [f64::MAX; 3],
            angular_drive_position_target: FQuat([0., 0., 0., 1.]),
            angular_drive_velocity_target: [0.; 3],
            angular_slerp_position_drive_enabled: false,
            angular_slerp_velocity_drive_enabled: false,
            angular_twist_position_drive_enabled: false,
            angular_twist_velocity_drive_enabled: false,
            angular_swing_position_drive_enabled: false,
            angular_swing_velocity_drive_enabled: false,
            angular_drive_force_mode: EJointForceMode::Acceleration,
            angular_drive_stiffness: [0.; 3],
            angular_drive_damping: [0.; 3],
            angular_drive_max_torque: [f64::MAX; 3],
            linear_break_force: 0.,
            linear_violation_callback_threshold: 0.,
            linear_plasticity_limit: 0.,
            linear_plasticity_type: EPlasticityType::Free,
            linear_plasticity_initial_distance_squared: 0.,
            angular_break_torque: 0.,
            angular_violation_callback_threshold: 0.,
            angular_plasticity_limit: 0.,
            contact_transfer_scale: 1.,
        }
    }
}

impl FPBDJointSettings {
    /// Clamp projections and limits into the ranges accepted by the solver.
    pub fn sanitize(&mut self) -> Result<(), String> {
        if self.connector_transforms.iter().any(|transform| {
            !transform.translation.iter().all(|value| value.is_finite())
                || !transform.rotation.0.iter().all(|value| value.is_finite())
        }) {
            return Err("Joint connector transforms contain non-finite values".into());
        }
        self.stiffness = self.stiffness.clamp(0., 1.);
        self.linear_projection = self.linear_projection.clamp(0., 1.);
        self.angular_projection = self.angular_projection.clamp(0., 1.);
        self.shock_propagation = self.shock_propagation.max(0.);
        self.teleport_distance = self.teleport_distance.max(0.);
        self.teleport_angle = self.teleport_angle.max(0.);
        self.parent_inv_mass_scale = self.parent_inv_mass_scale.max(0.);
        self.linear_limit = self.linear_limit.max(0.);
        self.angular_limits = self.angular_limits.map(|value| value.max(0.));
        self.contact_transfer_scale = self.contact_transfer_scale.max(0.);
        Ok(())
    }

    /// Set the linear motion type for one joint-local axis.
    pub fn set_linear_motion_type(
        &mut self,
        axis: usize,
        motion: EJointMotionType,
    ) -> Result<(), String> {
        let slot = self
            .linear_motion_types
            .get_mut(axis)
            .ok_or_else(|| format!("Invalid joint axis {axis}"))?;
        *slot = motion;
        Ok(())
    }

    /// Set the angular motion type for one joint-local axis.
    pub fn set_angular_motion_type(
        &mut self,
        axis: usize,
        motion: EJointMotionType,
    ) -> Result<(), String> {
        let slot = self
            .angular_motion_types
            .get_mut(axis)
            .ok_or_else(|| format!("Invalid joint axis {axis}"))?;
        *slot = motion;
        Ok(())
    }
}

/// Per-joint persistent solver state.
#[derive(Clone, Debug, Default)]
pub struct FPBDJointState {
    pub island: i32,
    pub level: i32,
    pub color: i32,
    pub island_size: i32,
    pub disabled: bool,
    pub broken: bool,
    pub breaking: bool,
    pub violating: bool,
    pub drive_target_changed: bool,
    pub linear_impulse: FVector,
    pub angular_impulse: FVector,
    pub linear_violation: f32,
    pub angular_violation: f32,
}

/// Solver-wide joint tuning parameters.
#[derive(Clone, Copy, Debug)]
pub struct FPBDJointSolverSettings {
    pub swing_twist_angle_tolerance: f64,
    pub position_tolerance: f64,
    pub angle_tolerance: f64,
    pub max_iterations: usize,
}

impl Default for FPBDJointSolverSettings {
    /// Construct solver settings with upstream-style tolerances.
    fn default() -> Self {
        Self {
            swing_twist_angle_tolerance: 0.001,
            position_tolerance: 0.001,
            angle_tolerance: 0.001,
            max_iterations: 8,
        }
    }
}

/// One joint constraint connecting two rigid particle indices.
#[derive(Clone, Debug)]
pub struct FPBDJointConstraint {
    pub particle0: usize,
    pub particle1: usize,
    pub settings: FPBDJointSettings,
    pub state: FPBDJointState,
}

impl FPBDJointConstraint {
    /// Construct a joint with identity settings and state values.
    pub fn new(
        particle0: usize,
        particle1: usize,
        settings: FPBDJointSettings,
    ) -> Result<Self, String> {
        let mut settings = settings;
        settings.sanitize()?;
        Ok(Self {
            particle0,
            particle1,
            settings,
            state: FPBDJointState::default(),
        })
    }
}

/// Container of PBD joint constraints.
#[derive(Clone, Debug, Default)]
pub struct FPBDJointConstraints {
    constraints: Vec<FPBDJointConstraint>,
    settings: FPBDJointSolverSettings,
}

impl FPBDJointConstraints {
    /// Construct an empty joint constraint container.
    pub fn new() -> Self {
        Self::default()
    }

    /// Borrow the joint solver settings.
    pub fn settings(&self) -> &FPBDJointSolverSettings {
        &self.settings
    }

    /// Mutably borrow the joint solver settings.
    pub fn settings_mut(&mut self) -> &mut FPBDJointSolverSettings {
        &mut self.settings
    }

    /// Count the stored joint constraints.
    pub fn num_constraints(&self) -> usize {
        self.constraints.len()
    }

    /// Report whether no joints are stored.
    pub fn is_empty(&self) -> bool {
        self.constraints.is_empty()
    }

    /// Append a new joint constraint and return its index.
    pub fn add_constraint(
        &mut self,
        particle0: usize,
        particle1: usize,
        settings: FPBDJointSettings,
    ) -> Result<usize, String> {
        let constraint = FPBDJointConstraint::new(particle0, particle1, settings)
            .map_err(|error| format!("Failed to add joint constraint: {error}"))?;
        self.constraints.push(constraint);
        Ok(self.constraints.len() - 1)
    }

    /// Borrow one joint constraint by index.
    pub fn get_constraint(&self, index: usize) -> Option<&FPBDJointConstraint> {
        self.constraints.get(index)
    }

    /// Mutably borrow one joint constraint by index.
    pub fn get_constraint_mut(&mut self, index: usize) -> Option<&mut FPBDJointConstraint> {
        self.constraints.get_mut(index)
    }

    /// Remove one joint constraint by index.
    pub fn remove_constraint(&mut self, index: usize) -> Option<FPBDJointConstraint> {
        if index < self.constraints.len() {
            Some(self.constraints.remove(index))
        } else {
            None
        }
    }

    /// Borrow every stored joint constraint.
    pub fn constraints(&self) -> &[FPBDJointConstraint] {
        &self.constraints
    }

    /// Mutably borrow every stored joint constraint.
    pub fn constraints_mut(&mut self) -> &mut [FPBDJointConstraint] {
        &mut self.constraints
    }
}
