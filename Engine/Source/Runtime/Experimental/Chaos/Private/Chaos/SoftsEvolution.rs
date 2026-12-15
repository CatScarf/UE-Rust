use ue_core::transform::FVector;

/// Soft-body evolution managing particle integration and PBD edge springs.
#[derive(Clone, Debug)]
pub struct FEvolution {
    positions: Vec<FVector>,
    velocities: Vec<FVector>,
    inverse_masses: Vec<f64>,
    springs: Vec<[usize; 2]>,
    rest_lengths: Vec<f64>,
    stiffnesses: Vec<f64>,
    gravity: FVector,
    num_iterations: usize,
    time: f64,
    step_count: u64,
}

impl Default for FEvolution {
    /// Construct an empty soft-body evolution.
    fn default() -> Self {
        Self {
            positions: Vec::new(),
            velocities: Vec::new(),
            inverse_masses: Vec::new(),
            springs: Vec::new(),
            rest_lengths: Vec::new(),
            stiffnesses: Vec::new(),
            gravity: [0., 0., -980.],
            num_iterations: 1,
            time: 0.,
            step_count: 0,
        }
    }
}

impl FEvolution {
    /// Construct an empty soft-body evolution.
    pub fn new() -> Self {
        Self::default()
    }

    /// Append one soft-body particle and return its index.
    pub fn add_particle(&mut self, position: FVector, inverse_mass: f64) -> Result<usize, String> {
        if !position.iter().all(|value| value.is_finite())
            || !inverse_mass.is_finite()
            || inverse_mass < 0.
        {
            return Err("Invalid soft-body particle state".into());
        }
        self.positions.push(position);
        self.velocities.push([0.; 3]);
        self.inverse_masses.push(inverse_mass);
        Ok(self.positions.len() - 1)
    }

    /// Add one PBD edge spring between two particles.
    pub fn add_spring(
        &mut self,
        start: usize,
        end: usize,
        rest_length: f64,
        stiffness: f64,
    ) -> Result<(), String> {
        if start >= self.positions.len()
            || end >= self.positions.len()
            || start == end
            || !rest_length.is_finite()
            || rest_length < 0.
            || !stiffness.is_finite()
            || stiffness < 0.
        {
            return Err("Invalid soft-body spring".into());
        }
        self.springs.push([start, end]);
        self.rest_lengths.push(rest_length);
        self.stiffnesses.push(stiffness.clamp(0., 1.));
        Ok(())
    }

    /// Replace the gravity vector.
    pub fn set_gravity(&mut self, gravity: FVector) -> Result<(), String> {
        if !gravity.iter().all(|value| value.is_finite()) {
            return Err(format!("Invalid soft-body gravity {gravity:?}"));
        }
        self.gravity = gravity;
        Ok(())
    }

    /// Replace the number of PBD iterations per step.
    pub fn set_num_iterations(&mut self, iterations: usize) -> Result<(), String> {
        if iterations == 0 {
            return Err("Soft-body iteration count must be positive".into());
        }
        self.num_iterations = iterations;
        Ok(())
    }

    /// Return the accumulated soft-body simulation time.
    pub fn get_time(&self) -> f64 {
        self.time
    }

    /// Return the number of completed soft-body steps.
    pub fn get_step(&self) -> u64 {
        self.step_count
    }

    /// Borrow the particle positions.
    pub fn get_positions(&self) -> &[FVector] {
        &self.positions
    }

    /// Borrow the particle velocities.
    pub fn get_velocities(&self) -> &[FVector] {
        &self.velocities
    }

    /// Borrow the inverse masses.
    pub fn get_inverse_masses(&self) -> &[f64] {
        &self.inverse_masses
    }

    /// Advance the soft-body simulation by one time step.
    pub fn step(&mut self, dt: f64) -> Result<(), String> {
        if !dt.is_finite() || dt <= 0. {
            return Err(format!("Invalid soft-body time step {dt}"));
        }
        let previous = self.positions.clone();
        for index in 0..self.positions.len() {
            if self.inverse_masses[index] <= 0. {
                continue;
            }
            for axis in 0..3 {
                self.velocities[index][axis] += self.gravity[axis] * dt;
                self.positions[index][axis] += self.velocities[index][axis] * dt;
            }
        }
        for _ in 0..self.num_iterations {
            for (spring_index, spring) in self.springs.iter().enumerate() {
                let start = spring[0];
                let end = spring[1];
                let delta: FVector = std::array::from_fn(|axis| {
                    self.positions[end][axis] - self.positions[start][axis]
                });
                let length = delta[0].hypot(delta[1]).hypot(delta[2]);
                if length <= 1e-12 {
                    continue;
                }
                let direction = delta.map(|value| value / length);
                let weight_start = self.inverse_masses[start].max(0.);
                let weight_end = self.inverse_masses[end].max(0.);
                let denominator = weight_start + weight_end;
                if denominator <= 1e-12 {
                    continue;
                }
                let scale = (length - self.rest_lengths[spring_index])
                    * self.stiffnesses[spring_index]
                    / denominator;
                for axis in 0..3 {
                    self.positions[start][axis] += direction[axis] * scale * weight_start;
                    self.positions[end][axis] -= direction[axis] * scale * weight_end;
                }
            }
        }
        for index in 0..self.positions.len() {
            for axis in 0..3 {
                self.velocities[index][axis] =
                    (self.positions[index][axis] - previous[index][axis]) / dt;
            }
        }
        self.time += dt;
        self.step_count += 1;
        Ok(())
    }
}
