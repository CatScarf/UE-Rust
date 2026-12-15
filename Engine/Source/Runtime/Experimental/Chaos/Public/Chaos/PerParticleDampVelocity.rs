use ue_core::transform::FVector;

/// Local velocity damping toward a reference center of mass and angular velocity.
#[derive(Clone, Debug)]
pub struct FPerParticleDampVelocity {
    pub linear_coefficient: f64,
    pub angular_coefficient: f64,
    pub x_cm: FVector,
    pub v_cm: FVector,
    pub omega: FVector,
}

impl Default for FPerParticleDampVelocity {
    /// Construct damping with the upstream default coefficient.
    fn default() -> Self {
        Self::new(0.01)
    }
}

impl FPerParticleDampVelocity {
    /// Construct damping with equal linear and angular coefficients.
    pub fn new(coefficient: f64) -> Self {
        Self {
            linear_coefficient: coefficient,
            angular_coefficient: coefficient,
            x_cm: [0.; 3],
            v_cm: [0.; 3],
            omega: [0.; 3],
        }
    }

    /// Report whether either damping coefficient is enabled.
    pub fn is_enabled(&self) -> bool {
        self.linear_coefficient > 0. || self.angular_coefficient > 0.
    }

    /// Set the center-of-mass reference state used by local damping.
    pub fn update_position_based_state(
        &mut self,
        x_cm: FVector,
        v_cm: FVector,
        omega: FVector,
    ) -> Result<(), String> {
        if !x_cm
            .iter()
            .chain(v_cm.iter())
            .chain(omega.iter())
            .all(|value| value.is_finite())
        {
            return Err("Invalid local damping reference state".into());
        }
        self.x_cm = x_cm;
        self.v_cm = v_cm;
        self.omega = omega;
        Ok(())
    }

    /// Apply relative linear and rotational damping to one particle velocity.
    pub fn apply(&self, position: FVector, velocity: &mut FVector) -> Result<(), String> {
        if !self.linear_coefficient.is_finite()
            || !self.angular_coefficient.is_finite()
            || !position.iter().all(|value| value.is_finite())
        {
            return Err("Invalid damping input".into());
        }
        let relative: FVector = std::array::from_fn(|axis| position[axis] - self.x_cm[axis]);
        let cross = [
            relative[1] * self.omega[2] - relative[2] * self.omega[1],
            relative[2] * self.omega[0] - relative[0] * self.omega[2],
            relative[0] * self.omega[1] - relative[1] * self.omega[0],
        ];
        for axis in 0..3 {
            let delta = self.linear_coefficient * (self.v_cm[axis] - velocity[axis])
                + self.angular_coefficient * cross[axis];
            velocity[axis] += delta;
        }
        Ok(())
    }
}
