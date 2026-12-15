use ue_core::transform::FVector;

/// Simulation-space acceleration and velocity frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FSimulationSpace {
    pub linear_acceleration: FVector,
    pub angular_acceleration: FVector,
    pub linear_velocity: FVector,
    pub angular_velocity: FVector,
}

/// Settings controlling how much simulation-space motion is applied to bodies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FSimulationSpaceSettings {
    pub master_alpha: f64,
    pub alpha: f64,
    pub enabled: bool,
    pub linear_acceleration_alpha: f64,
    pub coriolis_alpha: f64,
    pub centrifugal_alpha: f64,
    pub euler_alpha: f64,
    pub angular_acceleration_alpha: f64,
    pub linear_velocity_alpha: f64,
    pub angular_velocity_alpha: f64,
    pub external_linear_ether_drag: FVector,
}

impl Default for FSimulationSpaceSettings {
    /// Construct the upstream simulation space defaults.
    fn default() -> Self {
        Self {
            master_alpha: 0.,
            alpha: 0.,
            enabled: false,
            linear_acceleration_alpha: 1.,
            coriolis_alpha: 1.,
            centrifugal_alpha: 1.,
            euler_alpha: 1.,
            angular_acceleration_alpha: 1.,
            linear_velocity_alpha: 1.,
            angular_velocity_alpha: 1.,
            external_linear_ether_drag: [0.; 3],
        }
    }
}

impl FSimulationSpaceSettings {
    /// Enable or disable simulation-space frame motion.
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    /// Report whether simulation-space frame motion is enabled.
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }
}
