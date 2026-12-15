use ue_core::transform::FVector;

/// Base physics solver bookkeeping shared by Chaos evolution solvers.
#[derive(Clone, Debug)]
pub struct FPhysicsSolverBase {
    solver_name: String,
    time: f64,
    step: u64,
    time_step: f64,
    gravity: FVector,
    paused: bool,
}

impl FPhysicsSolverBase {
    /// Construct a solver base with a name and default time step.
    pub fn new(solver_name: String) -> Self {
        Self {
            solver_name,
            time: 0.,
            step: 0,
            time_step: 1. / 60.,
            gravity: [0., 0., -980.],
            paused: false,
        }
    }

    /// Return the solver name.
    pub fn get_solver_name(&self) -> &str {
        &self.solver_name
    }

    /// Return the accumulated simulation time.
    pub fn get_time(&self) -> f64 {
        self.time
    }

    /// Return the number of completed solver steps.
    pub fn get_step(&self) -> u64 {
        self.step
    }

    /// Return the configured fixed time step.
    pub fn get_time_step(&self) -> f64 {
        self.time_step
    }

    /// Replace the fixed time step.
    pub fn set_time_step(&mut self, time_step: f64) -> Result<(), String> {
        if !time_step.is_finite() || time_step <= 0. {
            return Err(format!("Invalid solver time step {time_step}"));
        }
        self.time_step = time_step;
        Ok(())
    }

    /// Return the gravity vector.
    pub fn get_gravity(&self) -> FVector {
        self.gravity
    }

    /// Replace the gravity vector.
    pub fn set_gravity(&mut self, gravity: FVector) -> Result<(), String> {
        if !gravity.iter().all(|value| value.is_finite()) {
            return Err(format!("Invalid solver gravity {gravity:?}"));
        }
        self.gravity = gravity;
        Ok(())
    }

    /// Pause or resume the solver.
    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
    }

    /// Report whether the solver is paused.
    pub fn is_paused(&self) -> bool {
        self.paused
    }

    /// Advance the solver by one time step.
    pub fn advance(&mut self, time_step: f64) -> Result<(), String> {
        if !time_step.is_finite() || time_step <= 0. {
            return Err(format!("Invalid advance time step {time_step}"));
        }
        if self.paused {
            return Ok(());
        }
        self.time += time_step;
        self.step += 1;
        Ok(())
    }

    /// Advance the solver using the configured fixed time step.
    pub fn advance_fixed(&mut self) -> Result<(), String> {
        let time_step = self.time_step;
        self.advance(time_step)
    }

    /// Reset time, step count and pause state.
    pub fn reset(&mut self) {
        self.time = 0.;
        self.step = 0;
        self.paused = false;
    }
}
