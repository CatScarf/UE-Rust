use ue_core::transform::FVector;

/// Settings controlling the character ground constraint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FCharacterGroundConstraintSettings {
    pub vertical_axis: FVector,
    pub target_height: f64,
    pub radial_force_limit: f64,
    pub friction_force_limit: f64,
    pub twist_torque_limit: f64,
    pub swing_torque_limit: f64,
    pub cos_max_walkable_slope_angle: f64,
    pub damping_factor: f64,
    pub assumed_on_ground_height: f64,
    pub motion_target_mass_bias: f64,
    pub radial_force_motion_target_scaling: f64,
    pub max_character_ground_mass_ratio: f64,
}

impl Default for FCharacterGroundConstraintSettings {
    /// Construct upstream default settings.
    fn default() -> Self {
        Self {
            vertical_axis: [0., 0., 1.],
            target_height: 0.,
            radial_force_limit: 1500.,
            friction_force_limit: 100.,
            twist_torque_limit: 1000.,
            swing_torque_limit: 5000.,
            cos_max_walkable_slope_angle: 0.633,
            damping_factor: 0.,
            assumed_on_ground_height: 2.,
            motion_target_mass_bias: 1.,
            radial_force_motion_target_scaling: 1.,
            max_character_ground_mass_ratio: -1.,
        }
    }
}

/// Dynamic per-frame data supplied to the character ground constraint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FCharacterGroundConstraintDynamicData {
    pub ground_normal: FVector,
    pub target_delta_position: FVector,
    pub target_delta_facing: f64,
    pub ground_distance: f64,
    pub cos_max_walkable_slope_angle: f64,
}

impl Default for FCharacterGroundConstraintDynamicData {
    /// Construct upstream default dynamic data.
    fn default() -> Self {
        Self {
            ground_normal: [0., 0., 1.],
            target_delta_position: [0.; 3],
            target_delta_facing: 0.,
            ground_distance: 1.0e10,
            cos_max_walkable_slope_angle: 0.633,
        }
    }
}
