/// Fixed-timestep simulation accumulator matching UE 6 FCRSimContainer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FCRSimContainer {
    pub time_step: f32,
    pub accumulated_time: f32,
    pub time_left_for_step: f32,
}

impl Default for FCRSimContainer {
    /// Construct a 60 Hz simulation container matching UE 6 default TimeStep = 1/60.
    fn default() -> Self {
        Self {
            time_step: 1.0 / 60.0,
            accumulated_time: 0.0,
            time_left_for_step: 0.0,
        }
    }
}

impl FCRSimContainer {
    /// Reset accumulated and remaining step timers.
    pub fn reset(&mut self) {
        self.accumulated_time = 0.0;
        self.time_left_for_step = 0.0;
    }

    /// Reset simulation time accumulators without altering container topology.
    pub fn reset_time(&mut self) {
        self.accumulated_time = 0.0;
        self.time_left_for_step = 0.0;
    }

    /// Advance fixed-step Verlet integration invoking callbacks per substep.
    pub fn step_verlet(
        &mut self,
        delta_time: f32,
        blend: f32,
        mut cache_prev: impl FnMut(),
        mut integrate: impl FnMut(f32, f32),
    ) {
        self.time_left_for_step -= delta_time;
        if self.time_left_for_step >= 0.0 || self.time_step <= 1.0e-6 {
            return;
        }
        while self.time_left_for_step < 0.0 {
            self.time_left_for_step += self.time_step;
            self.accumulated_time += self.time_step;
            cache_prev();
            integrate(blend, self.time_step);
        }
    }

    /// Advance fixed-step semi-explicit Euler integration invoking callbacks per substep.
    pub fn step_semi_explicit_euler(
        &mut self,
        delta_time: f32,
        mut cache_prev: impl FnMut(),
        mut integrate: impl FnMut(f32),
    ) {
        self.time_left_for_step -= delta_time;
        if self.time_left_for_step >= 0.0 || self.time_step <= 1.0e-6 {
            return;
        }
        while self.time_left_for_step < 0.0 {
            self.time_left_for_step += self.time_step;
            self.accumulated_time += self.time_step;
            cache_prev();
            integrate(self.time_step);
        }
    }
}
