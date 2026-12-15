use ue_core::transform::FVector;

use crate::character_ground_constraint_settings::{
    FCharacterGroundConstraintDynamicData, FCharacterGroundConstraintSettings,
};

/// Character-to-ground constraint pairing inputs and solver settings.
#[derive(Clone, Debug, Default)]
pub struct FCharacterGroundConstraint {
    pub settings: FCharacterGroundConstraintSettings,
    pub dynamic_data: FCharacterGroundConstraintDynamicData,
    pub character_index: usize,
    pub ground_index: Option<usize>,
}

impl FCharacterGroundConstraint {
    /// Construct a constraint connecting a character particle to an optional ground particle.
    pub fn new(character_index: usize, ground_index: Option<usize>) -> Self {
        Self {
            settings: FCharacterGroundConstraintSettings::default(),
            dynamic_data: FCharacterGroundConstraintDynamicData::default(),
            character_index,
            ground_index,
        }
    }

    /// Assign the character particle index.
    pub fn init(&mut self, character_index: usize, ground_index: Option<usize>) {
        self.character_index = character_index;
        self.ground_index = ground_index;
    }

    /// Validate that a normal vector is finite and non-degenerate.
    fn validate_normal(normal: FVector) -> Result<FVector, String> {
        if !normal.iter().all(|value| value.is_finite()) {
            return Err(format!("Invalid character ground vector {normal:?}"));
        }
        let length = normal[0].hypot(normal[1]).hypot(normal[2]);
        if length <= 1e-9 {
            return Err("Character ground vector has zero length".into());
        }
        Ok(normal.map(|value| value / length))
    }

    /// Set the world-space ground normal.
    pub fn set_ground_normal(&mut self, normal: FVector) -> Result<(), String> {
        self.dynamic_data.ground_normal = Self::validate_normal(normal)?;
        Ok(())
    }

    /// Return the world-space ground normal.
    pub fn get_ground_normal(&self) -> FVector {
        self.dynamic_data.ground_normal
    }

    /// Set the world-space vertical axis.
    pub fn set_vertical_axis(&mut self, axis: FVector) -> Result<(), String> {
        self.settings.vertical_axis = Self::validate_normal(axis)?;
        Ok(())
    }

    /// Return the world-space vertical axis.
    pub fn get_vertical_axis(&self) -> FVector {
        self.settings.vertical_axis
    }

    /// Set the desired distance from the character body to the ground.
    pub fn set_target_height(&mut self, height: f64) -> Result<(), String> {
        if !height.is_finite() {
            return Err("Character target height must be finite".into());
        }
        self.settings.target_height = height;
        Ok(())
    }

    /// Return the desired character-to-ground height.
    pub fn get_target_height(&self) -> f64 {
        self.settings.target_height
    }

    /// Set the current ground distance.
    pub fn set_ground_distance(&mut self, distance: f64) -> Result<(), String> {
        if !distance.is_finite() {
            return Err("Character ground distance must be finite".into());
        }
        self.dynamic_data.ground_distance = distance;
        Ok(())
    }

    /// Return the current ground distance.
    pub fn get_ground_distance(&self) -> f64 {
        self.dynamic_data.ground_distance
    }

    /// Set the vertical damping factor.
    pub fn set_damping_factor(&mut self, factor: f64) -> Result<(), String> {
        if !factor.is_finite() || factor < 0. {
            return Err(format!("Invalid character damping factor {factor}"));
        }
        self.settings.damping_factor = factor;
        Ok(())
    }

    /// Return the vertical damping factor.
    pub fn get_damping_factor(&self) -> f64 {
        self.settings.damping_factor
    }

    /// Set the height below which the character is assumed grounded.
    pub fn set_assumed_on_ground_height(&mut self, height: f64) -> Result<(), String> {
        if !height.is_finite() {
            return Err(format!("Invalid assumed ground height {height}"));
        }
        self.settings.assumed_on_ground_height = height;
        Ok(())
    }

    /// Return the assumed on-ground height.
    pub fn get_assumed_on_ground_height(&self) -> f64 {
        self.settings.assumed_on_ground_height
    }

    /// Set the maximum walkable slope angle in radians.
    pub fn set_max_walkable_slope_angle(&mut self, angle: f64) -> Result<(), String> {
        if !angle.is_finite() {
            return Err("Character slope angle must be finite".into());
        }
        let angle = angle.clamp(0., std::f64::consts::FRAC_PI_2);
        self.settings.cos_max_walkable_slope_angle = angle.cos();
        self.dynamic_data.cos_max_walkable_slope_angle = angle.cos();
        Ok(())
    }

    /// Return the maximum walkable slope angle in radians.
    pub fn get_max_walkable_slope_angle(&self) -> f64 {
        self.settings.cos_max_walkable_slope_angle.acos()
    }

    /// Set the cosine of the maximum walkable slope angle.
    pub fn set_cos_max_walkable_slope_angle(&mut self, cosine: f64) -> Result<(), String> {
        if !cosine.is_finite() {
            return Err("Character slope cosine must be finite".into());
        }
        let cosine = cosine.clamp(-1., 1.);
        self.settings.cos_max_walkable_slope_angle = cosine;
        self.dynamic_data.cos_max_walkable_slope_angle = cosine;
        Ok(())
    }

    /// Return the cosine of the maximum walkable slope angle.
    pub fn get_cos_max_walkable_slope_angle(&self) -> f64 {
        self.dynamic_data.cos_max_walkable_slope_angle
    }

    /// Set the target linear movement vector.
    pub fn set_target_delta_position(&mut self, delta: FVector) -> Result<(), String> {
        if !delta.iter().all(|value| value.is_finite()) {
            return Err(format!("Invalid character target delta {delta:?}"));
        }
        self.dynamic_data.target_delta_position = delta;
        Ok(())
    }

    /// Return the target linear movement vector.
    pub fn get_target_delta_position(&self) -> FVector {
        self.dynamic_data.target_delta_position
    }

    /// Set the target facing angle in radians.
    pub fn set_target_delta_facing(&mut self, angle: f64) -> Result<(), String> {
        if !angle.is_finite() {
            return Err("Character target facing must be finite".into());
        }
        self.dynamic_data.target_delta_facing = angle;
        Ok(())
    }

    /// Return the target facing angle.
    pub fn get_target_delta_facing(&self) -> f64 {
        self.dynamic_data.target_delta_facing
    }

    /// Set both linear and angular motion targets.
    pub fn set_motion_target(
        &mut self,
        target_position: FVector,
        target_facing: f64,
    ) -> Result<(), String> {
        self.set_target_delta_position(target_position)?;
        self.set_target_delta_facing(target_facing)
    }

    /// Set the radial force limit.
    pub fn set_radial_force_limit(&mut self, limit: f64) -> Result<(), String> {
        if !limit.is_finite() || limit < 0. {
            return Err(format!("Invalid radial force limit {limit}"));
        }
        self.settings.radial_force_limit = limit;
        Ok(())
    }

    /// Return the radial force limit.
    pub fn get_radial_force_limit(&self) -> f64 {
        self.settings.radial_force_limit
    }

    /// Set the friction force limit.
    pub fn set_friction_force_limit(&mut self, limit: f64) -> Result<(), String> {
        if !limit.is_finite() || limit < 0. {
            return Err(format!("Invalid friction force limit {limit}"));
        }
        self.settings.friction_force_limit = limit;
        Ok(())
    }

    /// Return the friction force limit.
    pub fn get_friction_force_limit(&self) -> f64 {
        self.settings.friction_force_limit
    }

    /// Set the twist torque limit.
    pub fn set_twist_torque_limit(&mut self, limit: f64) -> Result<(), String> {
        if !limit.is_finite() || limit < 0. {
            return Err(format!("Invalid twist torque limit {limit}"));
        }
        self.settings.twist_torque_limit = limit;
        Ok(())
    }

    /// Set the swing torque limit.
    pub fn set_swing_torque_limit(&mut self, limit: f64) -> Result<(), String> {
        if !limit.is_finite() || limit < 0. {
            return Err(format!("Invalid swing torque limit {limit}"));
        }
        self.settings.swing_torque_limit = limit;
        Ok(())
    }

    /// Set the motion target mass bias.
    pub fn set_motion_target_mass_bias(&mut self, bias: f64) -> Result<(), String> {
        if !bias.is_finite() || bias < 0. {
            return Err(format!("Invalid motion target mass bias {bias}"));
        }
        self.settings.motion_target_mass_bias = bias;
        Ok(())
    }

    /// Set the radial force motion target scaling.
    pub fn set_radial_force_motion_target_scaling(&mut self, scaling: f64) -> Result<(), String> {
        if !scaling.is_finite() || scaling < 0. {
            return Err(format!("Invalid motion target scaling {scaling}"));
        }
        self.settings.radial_force_motion_target_scaling = scaling;
        Ok(())
    }

    /// Set the maximum character-to-ground mass ratio.
    pub fn set_max_character_ground_mass_ratio(&mut self, ratio: f64) -> Result<(), String> {
        if !ratio.is_finite() {
            return Err(format!("Invalid character ground mass ratio {ratio}"));
        }
        self.settings.max_character_ground_mass_ratio = ratio;
        Ok(())
    }
}
