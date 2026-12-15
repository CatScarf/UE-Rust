/// PBD stiffness parameter fit and simulation-dependent lookup table.
#[derive(Clone, Debug)]
pub struct FPBDStiffness {
    pub weighted_value: [f64; 2],
    pub max_stiffness: f64,
    pub parameter_fit_base: f64,
    pub parameter_fit_log_base: f64,
    pub prev_dt_or_max_stiffness: f64,
    pub prev_num_iterations: i32,
    pub values: [f64; 16],
}

impl Default for FPBDStiffness {
    /// Construct stiffness with zero weighted value and default fit base.
    fn default() -> Self {
        let base = 1.0e3_f64;
        Self {
            weighted_value: [0., 0.],
            max_stiffness: 1.,
            parameter_fit_base: base,
            parameter_fit_log_base: base.ln(),
            prev_dt_or_max_stiffness: 0.,
            prev_num_iterations: 0,
            values: [0.; 16],
        }
    }
}

impl FPBDStiffness {
    /// Construct stiffness data from low/high weighted values and a maximum.
    pub fn new(
        weighted_value: [f64; 2],
        parameter_fit_base: f64,
        max_stiffness: f64,
    ) -> Result<Self, String> {
        if !parameter_fit_base.is_finite()
            || parameter_fit_base <= 1.
            || !max_stiffness.is_finite()
            || max_stiffness < 0.
        {
            return Err("Invalid PBD stiffness configuration".into());
        }
        let mut stiffness = Self {
            parameter_fit_base,
            parameter_fit_log_base: parameter_fit_base.ln(),
            max_stiffness,
            ..Self::default()
        };
        stiffness.set_weighted_value(weighted_value, max_stiffness)?;
        Ok(stiffness)
    }

    /// Clamp the low and high stiffness values into the valid range.
    pub fn set_weighted_value(
        &mut self,
        weighted_value: [f64; 2],
        max_stiffness: f64,
    ) -> Result<(), String> {
        if weighted_value.iter().any(|value| !value.is_finite())
            || !max_stiffness.is_finite()
            || max_stiffness < 0.
        {
            return Err("Invalid PBD weighted stiffness value".into());
        }
        self.max_stiffness = max_stiffness;
        self.weighted_value = [
            weighted_value[0].clamp(0., max_stiffness),
            weighted_value[1].clamp(0., max_stiffness),
        ];
        Ok(())
    }

    /// Return the clamped low and high stiffness values.
    pub fn get_weighted_value(&self) -> [f64; 2] {
        self.weighted_value
    }

    /// Compute the exponential parameter fit from a unit input value.
    pub fn calc_exponential_parameter_fit(
        parameter_fit_base: f64,
        parameter_fit_log_base: f64,
        value: f64,
    ) -> f64 {
        ((parameter_fit_log_base * value).exp() - 1.) / (parameter_fit_base - 1.)
    }

    /// Compute one simulation-dependent stiffness value for a unit input.
    fn simulation_value(
        parameter_fit_base: f64,
        parameter_fit_log_base: f64,
        value: f64,
        exponent: f64,
    ) -> f64 {
        if value <= 1e-15 {
            return 0.;
        }
        if value >= 1. - 1e-15 {
            return 1.;
        }
        let parameter_fit =
            Self::calc_exponential_parameter_fit(parameter_fit_base, parameter_fit_log_base, value);
        let log_value = (1. - parameter_fit).ln();
        1. - (log_value * exponent).exp()
    }

    /// Rebuild the lookup table for the PBD iteration count and time step.
    pub fn apply_pbd_values(&mut self, dt: f64, num_iterations: i32) -> Result<(), String> {
        if !dt.is_finite() || dt <= 0. || num_iterations <= 0 {
            return Err("PBD stiffness requires a positive time step and iteration count".into());
        }
        let exponent = dt * 120. / num_iterations as f64;
        if dt != self.prev_dt_or_max_stiffness || num_iterations != self.prev_num_iterations {
            self.prev_dt_or_max_stiffness = dt;
            self.prev_num_iterations = num_iterations;
        }
        let count = self.values.len();
        let low = self.weighted_value[0];
        let high = self.weighted_value[1];
        let base = self.parameter_fit_base;
        let log_base = self.parameter_fit_log_base;
        for (index, value) in self.values.iter_mut().enumerate() {
            let input = index as f64 / (count - 1) as f64;
            let fitted = Self::simulation_value(base, log_base, input, exponent);
            *value = low + (high - low) * fitted;
        }
        Ok(())
    }

    /// Rebuild the lookup table for XPBD with a maximum stiffness clamp.
    pub fn apply_xpbd_values(&mut self, max_stiffness: f64) -> Result<(), String> {
        if !max_stiffness.is_finite() || max_stiffness < 0. {
            return Err(format!("Invalid XPBD max stiffness {max_stiffness}"));
        }
        self.prev_dt_or_max_stiffness = max_stiffness;
        self.prev_num_iterations = 0;
        let count = self.values.len();
        let low = self.weighted_value[0];
        let high = self.weighted_value[1];
        for (index, value) in self.values.iter_mut().enumerate() {
            let input = index as f64 / (count - 1) as f64;
            *value = (low + (high - low) * input).min(max_stiffness);
        }
        Ok(())
    }
}
