use ue_core::transform::{FQuat, FTransform, FVector};

use crate::{FAABB3, FCollisionShape};

/// Cross product of two vectors.
fn cross(left: FVector, right: FVector) -> FVector {
    [
        left[1] * right[2] - left[2] * right[1],
        left[2] * right[0] - left[0] * right[2],
        left[0] * right[1] - left[1] * right[0],
    ]
}

/// Subtract two vectors component-wise.
fn subtract(left: FVector, right: FVector) -> FVector {
    std::array::from_fn(|axis| left[axis] - right[axis])
}

/// Compute a vector magnitude.
fn magnitude(value: FVector) -> f64 {
    value[0].hypot(value[1]).hypot(value[2])
}

/// Validate and normalize a quaternion before storing it.
fn normalize_quaternion(rotation: FQuat) -> Result<FQuat, String> {
    if !rotation.0.iter().all(|value| value.is_finite()) {
        return Err(format!("Invalid rotation quaternion {:?}", rotation.0));
    }
    let norm = rotation
        .0
        .iter()
        .map(|value| value * value)
        .sum::<f64>()
        .sqrt();
    if !norm.is_finite() || norm <= f64::EPSILON {
        return Err(format!("Degenerate rotation quaternion {:?}", rotation.0));
    }
    Ok(FQuat(rotation.0.map(|value| value / norm)))
}

/// Multiply a 3x3 matrix by a vector.
fn matrix_vector(matrix: [[f64; 3]; 3], vector: FVector) -> FVector {
    std::array::from_fn(|row| {
        matrix[row][0] * vector[0] + matrix[row][1] * vector[1] + matrix[row][2] * vector[2]
    })
}

/// Invert a 3x3 matrix, rejecting singular or non-finite inputs.
fn invert_matrix(matrix: [[f64; 3]; 3]) -> Result<[[f64; 3]; 3], String> {
    let [a, b, c] = matrix[0];
    let [d, e, f] = matrix[1];
    let [g, h, i] = matrix[2];
    let determinant = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);
    if !determinant.is_finite() || determinant.abs() <= 1e-18 {
        return Err(format!("Singular 3x3 matrix {matrix:?}"));
    }
    Ok([
        [
            (e * i - f * h) / determinant,
            (c * h - b * i) / determinant,
            (b * f - c * e) / determinant,
        ],
        [
            (f * g - d * i) / determinant,
            (a * i - c * g) / determinant,
            (c * d - a * f) / determinant,
        ],
        [
            (d * h - e * g) / determinant,
            (b * g - a * h) / determinant,
            (a * e - b * d) / determinant,
        ],
    ])
}

/// Rigid body particle with center-of-mass transform and velocity state.
#[derive(Clone, Debug)]
pub struct FPBDRigidParticle {
    pub shape: FCollisionShape,
    pub position: FVector,
    pub rotation: FQuat,
    pub linear_velocity: FVector,
    pub angular_velocity: FVector,
    pub inverse_mass: f64,
    pub inverse_inertia_local: [[f64; 3]; 3],
    pub bounds: FAABB3,
    pub sleeping: bool,
}

impl FPBDRigidParticle {
    /// Construct a dynamic particle with mass properties derived from its shape.
    pub fn new_dynamic(
        shape: FCollisionShape,
        mass: f64,
        position: FVector,
        rotation: FQuat,
    ) -> Result<Self, String> {
        shape
            .validate()
            .map_err(|error| format!("Invalid particle shape: {error}"))?;
        if !mass.is_finite() || mass <= 0. {
            return Err(format!("Invalid rigid particle mass {mass}"));
        }
        if !position.iter().all(|value| value.is_finite()) {
            return Err(format!("Invalid rigid particle position {position:?}"));
        }
        let rotation = normalize_quaternion(rotation)
            .map_err(|error| format!("Invalid particle rotation: {error}"))?;
        let inertia = shape
            .inertia_tensor(mass)
            .map_err(|error| format!("Failed to compute particle inertia: {error}"))?;
        let inverse_inertia_local = invert_matrix(inertia)
            .map_err(|error| format!("Failed to invert particle inertia: {error}"))?;
        let mut particle = Self {
            shape,
            position,
            rotation,
            linear_velocity: [0.; 3],
            angular_velocity: [0.; 3],
            inverse_mass: 1. / mass,
            inverse_inertia_local,
            bounds: FAABB3::empty(),
            sleeping: false,
        };
        particle
            .update_bounds()
            .map_err(|error| format!("Failed to initialize particle bounds: {error}"))?;
        Ok(particle)
    }

    /// Construct an immovable particle with zero inverse mass and inertia.
    pub fn new_static(
        shape: FCollisionShape,
        position: FVector,
        rotation: FQuat,
    ) -> Result<Self, String> {
        shape
            .validate()
            .map_err(|error| format!("Invalid static particle shape: {error}"))?;
        if !position.iter().all(|value| value.is_finite()) {
            return Err(format!("Invalid static particle position {position:?}"));
        }
        let rotation = normalize_quaternion(rotation)
            .map_err(|error| format!("Invalid static particle rotation: {error}"))?;
        let mut particle = Self {
            shape,
            position,
            rotation,
            linear_velocity: [0.; 3],
            angular_velocity: [0.; 3],
            inverse_mass: 0.,
            inverse_inertia_local: [[0.; 3]; 3],
            bounds: FAABB3::empty(),
            sleeping: false,
        };
        particle
            .update_bounds()
            .map_err(|error| format!("Failed to initialize static particle bounds: {error}"))?;
        Ok(particle)
    }

    /// Report whether the particle can be accelerated by forces and impulses.
    pub fn is_dynamic(&self) -> bool {
        self.inverse_mass > 0.
    }

    /// Build the rigid transform used to place the particle shape.
    pub fn transform(&self) -> FTransform {
        FTransform {
            rotation: self.rotation,
            translation: self.position,
            scale: [1.; 3],
        }
    }

    /// Recompute the world-space bounds from the current transform.
    pub fn update_bounds(&mut self) -> Result<(), String> {
        let bounds = self
            .shape
            .world_bounds(&self.transform())
            .ok_or_else(|| format!("Failed to compute bounds for shape at {:?}", self.position))?;
        self.bounds = bounds;
        Ok(())
    }

    /// Compute the world-space inverse inertia tensor from the local tensor.
    pub fn world_inverse_inertia(&self) -> [[f64; 3]; 3] {
        let axes = [
            self.rotation.rotate([1., 0., 0.]),
            self.rotation.rotate([0., 1., 0.]),
            self.rotation.rotate([0., 0., 1.]),
        ];
        let mut world = [[0.; 3]; 3];
        for row in 0..3 {
            for column in 0..3 {
                let mut sum = 0.;
                for inner_row in 0..3 {
                    for inner_column in 0..3 {
                        sum += axes[inner_row][row]
                            * self.inverse_inertia_local[inner_row][inner_column]
                            * axes[inner_column][column];
                    }
                }
                world[row][column] = sum;
            }
        }
        world
    }

    /// Compute the velocity of a world point rigidly attached to the particle.
    pub fn velocity_at(&self, point: FVector) -> FVector {
        let offset = subtract(point, self.position);
        let rotational = cross(self.angular_velocity, offset);
        std::array::from_fn(|axis| self.linear_velocity[axis] + rotational[axis])
    }

    /// Apply an impulse at a world point, updating linear and angular velocity.
    pub fn apply_impulse_at(&mut self, impulse: FVector, point: FVector) -> Result<(), String> {
        if !impulse.iter().all(|value| value.is_finite())
            || !point.iter().all(|value| value.is_finite())
        {
            return Err(format!("Invalid impulse {impulse:?} at point {point:?}"));
        }
        if self.inverse_mass <= 0. {
            return Ok(());
        }
        let offset = subtract(point, self.position);
        for axis in 0..3 {
            self.linear_velocity[axis] += impulse[axis] * self.inverse_mass;
        }
        let torque = cross(offset, impulse);
        let angular_change = matrix_vector(self.world_inverse_inertia(), torque);
        for axis in 0..3 {
            self.angular_velocity[axis] += angular_change[axis];
        }
        if !self.linear_velocity.iter().all(|value| value.is_finite())
            || !self.angular_velocity.iter().all(|value| value.is_finite())
        {
            return Err("Impulse produced non-finite particle velocity".into());
        }
        self.sleeping = false;
        Ok(())
    }

    /// Clear the sleep flag and allow future integration.
    pub fn wake(&mut self) {
        self.sleeping = false;
    }

    /// Stop the particle and mark it asleep.
    pub fn sleep(&mut self) {
        self.sleeping = true;
        self.linear_velocity = [0.; 3];
        self.angular_velocity = [0.; 3];
    }

    /// Accelerate a dynamic particle with gravity over one time step.
    pub fn integrate_velocity(&mut self, gravity: FVector, dt: f64) -> Result<(), String> {
        if !dt.is_finite() || dt < 0. {
            return Err(format!("Invalid integration time step {dt}"));
        }
        if !gravity.iter().all(|value| value.is_finite()) {
            return Err(format!("Invalid gravity {gravity:?}"));
        }
        if self.sleeping || self.inverse_mass <= 0. {
            return Ok(());
        }
        for axis in 0..3 {
            self.linear_velocity[axis] += gravity[axis] * dt;
        }
        if !self.linear_velocity.iter().all(|value| value.is_finite()) {
            return Err("Gravity produced non-finite particle velocity".into());
        }
        Ok(())
    }

    /// Symplectically integrate the transform from the current velocities.
    pub fn integrate_position(&mut self, dt: f64) -> Result<(), String> {
        if !dt.is_finite() || dt < 0. {
            return Err(format!("Invalid integration time step {dt}"));
        }
        if self.sleeping {
            return Ok(());
        }
        for axis in 0..3 {
            self.position[axis] += self.linear_velocity[axis] * dt;
        }
        let angular_speed = magnitude(self.angular_velocity);
        if angular_speed.is_finite() && angular_speed > 1e-12 {
            let angle = angular_speed * dt;
            let half = angle * 0.5;
            let (sine, cosine) = half.sin_cos();
            let scale = sine / angular_speed;
            let delta = FQuat([
                self.angular_velocity[0] * scale,
                self.angular_velocity[1] * scale,
                self.angular_velocity[2] * scale,
                cosine,
            ]);
            let composed = delta.compose(self.rotation);
            self.rotation = normalize_quaternion(composed)
                .map_err(|error| format!("Failed to integrate particle rotation: {error}"))?;
        }
        if !self.position.iter().all(|value| value.is_finite())
            || !self.rotation.0.iter().all(|value| value.is_finite())
        {
            return Err("Integration produced a non-finite particle transform".into());
        }
        self.update_bounds()
            .map_err(|error| format!("Failed to update integrated particle bounds: {error}"))
    }
}

/// Dense array of rigid particles addressed by stable indices.
#[derive(Clone, Debug, Default)]
pub struct FPBDRigidParticles {
    particles: Vec<FPBDRigidParticle>,
}

impl FPBDRigidParticles {
    /// Construct an empty particle array.
    pub fn new() -> Self {
        Self::default()
    }

    /// Count the stored particles.
    pub fn len(&self) -> usize {
        self.particles.len()
    }

    /// Report whether the array holds no particles.
    pub fn is_empty(&self) -> bool {
        self.particles.is_empty()
    }

    /// Borrow one particle by index.
    pub fn get(&self, index: usize) -> Option<&FPBDRigidParticle> {
        self.particles.get(index)
    }

    /// Mutably borrow one particle by index.
    pub fn get_mut(&mut self, index: usize) -> Option<&mut FPBDRigidParticle> {
        self.particles.get_mut(index)
    }

    /// Borrow every particle in index order.
    pub fn particles(&self) -> &[FPBDRigidParticle] {
        &self.particles
    }

    /// Mutably borrow every particle in index order.
    pub fn particles_mut(&mut self) -> &mut [FPBDRigidParticle] {
        &mut self.particles
    }

    /// Iterate over all particles in index order.
    pub fn iter(&self) -> impl Iterator<Item = &FPBDRigidParticle> {
        self.particles.iter()
    }

    /// Append a prepared particle and return its index.
    pub fn push(&mut self, particle: FPBDRigidParticle) -> usize {
        self.particles.push(particle);
        self.particles.len() - 1
    }

    /// Append a dynamic particle built from a shape and mass.
    pub fn add_dynamic(
        &mut self,
        shape: FCollisionShape,
        mass: f64,
        position: FVector,
        rotation: FQuat,
    ) -> Result<usize, String> {
        let particle = FPBDRigidParticle::new_dynamic(shape, mass, position, rotation)
            .map_err(|error| format!("Failed to add dynamic particle: {error}"))?;
        Ok(self.push(particle))
    }

    /// Append an immovable static particle built from a shape.
    pub fn add_static(
        &mut self,
        shape: FCollisionShape,
        position: FVector,
        rotation: FQuat,
    ) -> Result<usize, String> {
        let particle = FPBDRigidParticle::new_static(shape, position, rotation)
            .map_err(|error| format!("Failed to add static particle: {error}"))?;
        Ok(self.push(particle))
    }

    /// Advance every awake particle velocity by gravity.
    pub fn integrate_velocities(&mut self, gravity: FVector, dt: f64) -> Result<(), String> {
        for (index, particle) in self.particles.iter_mut().enumerate() {
            particle.integrate_velocity(gravity, dt).map_err(|error| {
                format!("Failed to integrate particle {index} velocity: {error}")
            })?;
        }
        Ok(())
    }

    /// Advance every awake particle transform from its velocity state.
    pub fn integrate_positions(&mut self, dt: f64) -> Result<(), String> {
        for (index, particle) in self.particles.iter_mut().enumerate() {
            particle.integrate_position(dt).map_err(|error| {
                format!("Failed to integrate particle {index} position: {error}")
            })?;
        }
        Ok(())
    }

    /// Recompute bounds for every particle.
    pub fn update_bounds(&mut self) -> Result<(), String> {
        for (index, particle) in self.particles.iter_mut().enumerate() {
            particle
                .update_bounds()
                .map_err(|error| format!("Failed to update particle {index} bounds: {error}"))?;
        }
        Ok(())
    }

    /// Wake every dynamic particle.
    pub fn wake_all(&mut self) {
        for particle in &mut self.particles {
            particle.wake();
        }
    }
}
