use ue_core::transform::FVector;

/// Dot product of two vectors.
fn dot(left: FVector, right: FVector) -> f64 {
    left[0] * right[0] + left[1] * right[1] + left[2] * right[2]
}

/// Cross product of two vectors.
fn cross(left: FVector, right: FVector) -> FVector {
    [
        left[1] * right[2] - left[2] * right[1],
        left[2] * right[0] - left[0] * right[2],
        left[0] * right[1] - left[1] * right[0],
    ]
}

/// Aerodynamic wind and pressure field applied to triangle elements.
#[derive(Clone, Debug)]
pub struct FVelocityAndPressureField {
    velocity: FVector,
    elements: Vec<[usize; 3]>,
    forces: Vec<FVector>,
    drag: f64,
    outer_drag: f64,
    lift: f64,
    outer_lift: f64,
    pressure: f64,
    quarter_rho: f64,
    turbulence_ratio: f64,
    max_velocity: Option<f64>,
}

impl Default for FVelocityAndPressureField {
    /// Construct an aerodynamic field with drag and lift disabled.
    fn default() -> Self {
        Self {
            velocity: [0.; 3],
            elements: Vec::new(),
            forces: Vec::new(),
            drag: 0.5,
            outer_drag: 0.5,
            lift: 0.1,
            outer_lift: 0.1,
            pressure: 0.,
            quarter_rho: 0.,
            turbulence_ratio: 1.,
            max_velocity: None,
        }
    }
}

impl FVelocityAndPressureField {
    /// Construct a field with the supplied aerodynamic coefficients and density.
    pub fn new(
        drag: f64,
        outer_drag: f64,
        lift: f64,
        outer_lift: f64,
        pressure: f64,
        rho: f64,
        turbulence_ratio: f64,
    ) -> Result<Self, String> {
        let values = [
            drag,
            outer_drag,
            lift,
            outer_lift,
            pressure,
            rho,
            turbulence_ratio,
        ];
        if values.iter().any(|value| !value.is_finite()) || rho < 0. || turbulence_ratio < 0. {
            return Err("Velocity field coefficients must be finite and non-negative".into());
        }
        if [drag, outer_drag, lift, outer_lift]
            .iter()
            .any(|value| !(0. ..=10.).contains(value))
        {
            return Err("Velocity field drag and lift coefficients must be in [0, 10]".into());
        }
        Ok(Self {
            drag,
            outer_drag,
            lift,
            outer_lift,
            pressure,
            quarter_rho: rho * 0.25,
            turbulence_ratio,
            ..Self::default()
        })
    }

    /// Set the flow velocity vector.
    pub fn set_velocity(&mut self, velocity: FVector) -> Result<(), String> {
        if !velocity.iter().all(|value| value.is_finite()) {
            return Err(format!("Invalid velocity field velocity {velocity:?}"));
        }
        self.velocity = velocity;
        Ok(())
    }

    /// Return the flow velocity vector.
    pub fn get_velocity(&self) -> FVector {
        self.velocity
    }

    /// Replace the triangle elements receiving aerodynamic forces.
    pub fn set_elements(&mut self, elements: Vec<[usize; 3]>) -> Result<(), String> {
        self.elements = elements;
        self.forces = vec![[0.; 3]; self.elements.len()];
        Ok(())
    }

    /// Borrow the triangle elements.
    pub fn get_elements(&self) -> &[[usize; 3]] {
        &self.elements
    }

    /// Borrow the forces computed for each triangle element.
    pub fn get_forces(&self) -> &[FVector] {
        &self.forces
    }

    /// Report whether any pressure or aerodynamic coefficient is active.
    pub fn is_active(&self) -> bool {
        self.quarter_rho > 0. && (self.lift > 0. || self.outer_lift > 0. || self.pressure != 0.)
    }

    /// Limit the relative flow velocity magnitude used by force calculations.
    pub fn set_max_velocity(&mut self, max_velocity: Option<f64>) -> Result<(), String> {
        if let Some(value) = max_velocity
            && (!value.is_finite() || value <= 0.)
        {
            return Err(format!("Invalid velocity field max velocity {value}"));
        }
        self.max_velocity = max_velocity;
        Ok(())
    }

    /// Compute the aerodynamic force of one triangle element.
    fn calculate_force(
        &self,
        positions: &[FVector],
        velocities: &[FVector],
        element_index: usize,
    ) -> Result<FVector, String> {
        let element = self
            .elements
            .get(element_index)
            .ok_or_else(|| format!("Velocity field element {element_index} does not exist"))?;
        let mut points: [FVector; 3] = [[0.; 3]; 3];
        let mut point_velocities: [FVector; 3] = [[0.; 3]; 3];
        for (slot, &index) in element.iter().enumerate() {
            let Some(position) = positions.get(index) else {
                return Err(format!("Velocity field particle {index} is out of range"));
            };
            let Some(velocity) = velocities.get(index) else {
                return Err(format!("Velocity field particle {index} is out of range"));
            };
            points[slot] = *position;
            point_velocities[slot] = *velocity;
        }
        let normal_raw = cross(
            std::array::from_fn(|axis| points[2][axis] - points[0][axis]),
            std::array::from_fn(|axis| points[1][axis] - points[0][axis]),
        );
        let double_area = normal_raw[0].hypot(normal_raw[1]).hypot(normal_raw[2]);
        let normal = if double_area > 1e-18 {
            normal_raw.map(|value| value / double_area)
        } else {
            [0.; 3]
        };
        let surface_velocity: FVector = std::array::from_fn(|axis| {
            (point_velocities[0][axis] + point_velocities[1][axis] + point_velocities[2][axis]) / 3.
        });
        let mut relative: FVector =
            std::array::from_fn(|axis| self.velocity[axis] - surface_velocity[axis]);
        if let Some(max_velocity) = self.max_velocity {
            let speed_squared =
                relative[0] * relative[0] + relative[1] * relative[1] + relative[2] * relative[2];
            let max_squared = max_velocity * max_velocity;
            if speed_squared > max_squared {
                let scale = (max_squared / speed_squared).sqrt();
                relative = relative.map(|value| value * scale);
            }
        }
        let v_dot_n = dot(relative, normal);
        let v_squared = dot(relative, relative);
        let turbulence_factor = if v_squared > 1e-6 {
            (1. - self.turbulence_ratio) / v_squared.sqrt() + self.turbulence_ratio
        } else {
            1.
        };
        let aerodynamic: FVector = if v_dot_n >= 0. {
            std::array::from_fn(|axis| {
                (self.drag - self.lift) * v_dot_n * relative[axis]
                    + self.lift * v_squared * normal[axis]
            })
        } else {
            std::array::from_fn(|axis| {
                (self.outer_lift - self.outer_drag) * v_dot_n * relative[axis]
                    - self.outer_lift * v_squared * normal[axis]
            })
        };
        let force_scale = self.quarter_rho * double_area * turbulence_factor;
        let pressure_scale = double_area * 0.5 * self.pressure;
        Ok(std::array::from_fn(|axis| {
            aerodynamic[axis] * force_scale + pressure_scale * normal[axis]
        }))
    }

    /// Recompute the forces of every triangle element.
    pub fn update_forces(
        &mut self,
        positions: &[FVector],
        velocities: &[FVector],
    ) -> Result<(), String> {
        let mut forces = Vec::with_capacity(self.elements.len());
        for element_index in 0..self.elements.len() {
            forces.push(self.calculate_force(positions, velocities, element_index)?);
        }
        self.forces = forces;
        Ok(())
    }

    /// Apply aerodynamic forces as per-vertex accelerations weighted by inverse mass.
    pub fn apply(
        &mut self,
        positions: &[FVector],
        velocities: &[FVector],
        inverse_masses: &[f64],
        accelerations: &mut [FVector],
    ) -> Result<(), String> {
        self.update_forces(positions, velocities)?;
        if accelerations.len() < positions.len() || inverse_masses.len() < positions.len() {
            return Err("Velocity field particle arrays are too short".into());
        }
        for (element, force) in self.elements.iter().zip(self.forces.iter()) {
            for &index in element {
                let inverse_mass = inverse_masses[index];
                if inverse_mass <= 0. {
                    continue;
                }
                for axis in 0..3 {
                    accelerations[index][axis] += force[axis] * inverse_mass;
                }
            }
        }
        Ok(())
    }
}
