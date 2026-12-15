use ue_core::transform::FVector;

/// Settings of one vehicle suspension constraint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FPBDSuspensionSettings {
    pub enabled: bool,
    pub hardstop_stiffness: f64,
    pub hardstop_velocity_compensation: f64,
    pub spring_preload: f64,
    pub spring_stiffness: f64,
    pub spring_damping: f64,
    pub min_length: f64,
    pub max_length: f64,
    pub axis: FVector,
    pub target: FVector,
    pub normal: FVector,
}

impl Default for FPBDSuspensionSettings {
    /// Construct the upstream suspension defaults.
    fn default() -> Self {
        Self {
            enabled: false,
            hardstop_stiffness: 1.,
            hardstop_velocity_compensation: 1.,
            spring_preload: 0.,
            spring_stiffness: 0.,
            spring_damping: 0.,
            min_length: 0.,
            max_length: 0.,
            axis: [0., 0., 1.],
            target: [0.; 3],
            normal: [0.; 3],
        }
    }
}

/// Results produced by one suspension constraint solve.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FPBDSuspensionResults {
    pub net_push_out: FVector,
    pub hard_stop_net_push_out: FVector,
    pub hard_stop_net_impulse: FVector,
    pub length: f64,
}

impl FPBDSuspensionResults {
    /// Clear all accumulated results.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// Local suspension attachment offset on the body.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FSuspensionLocation {
    pub location: FVector,
}
