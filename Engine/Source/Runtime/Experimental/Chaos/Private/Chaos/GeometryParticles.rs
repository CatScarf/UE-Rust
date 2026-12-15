use ue_core::transform::{FQuat, FVector};

use crate::bounding_volume::FAABB3;

/// Geometry particle storage for positions, rotations, inverse masses and bounds.
#[derive(Clone, Debug, Default)]
pub struct TGeometryParticlesImp {
    positions: Vec<FVector>,
    rotations: Vec<FQuat>,
    inverse_masses: Vec<f64>,
    bounds: Vec<FAABB3>,
}

impl TGeometryParticlesImp {
    /// Construct an empty geometry particle container.
    pub fn new() -> Self {
        Self::default()
    }

    /// Return the number of stored geometry particles.
    pub fn num_particles(&self) -> usize {
        self.positions.len()
    }

    /// Add one geometry particle and return its index.
    pub fn add_particle(
        &mut self,
        position: FVector,
        rotation: FQuat,
        inverse_mass: f64,
    ) -> Result<usize, String> {
        if !position.iter().all(|value| value.is_finite())
            || !rotation.0.iter().all(|value| value.is_finite())
            || !inverse_mass.is_finite()
            || inverse_mass < 0.
        {
            return Err("Invalid geometry particle state".into());
        }
        self.positions.push(position);
        self.rotations.push(rotation);
        self.inverse_masses.push(inverse_mass);
        self.bounds.push(FAABB3::new(position, position));
        Ok(self.positions.len() - 1)
    }

    /// Return the world position of one particle.
    pub fn get_x(&self, index: usize) -> Result<FVector, String> {
        self.positions
            .get(index)
            .copied()
            .ok_or_else(|| format!("Geometry particle {index} does not exist"))
    }

    /// Return the world rotation of one particle.
    pub fn get_r(&self, index: usize) -> Result<FQuat, String> {
        self.rotations
            .get(index)
            .copied()
            .ok_or_else(|| format!("Geometry particle {index} does not exist"))
    }

    /// Return the inverse mass of one particle.
    pub fn get_inv_m(&self, index: usize) -> Result<f64, String> {
        self.inverse_masses
            .get(index)
            .copied()
            .ok_or_else(|| format!("Geometry particle {index} does not exist"))
    }

    /// Replace the world position of one particle.
    pub fn set_x(&mut self, index: usize, position: FVector) -> Result<(), String> {
        if !position.iter().all(|value| value.is_finite()) {
            return Err("Geometry particle position must be finite".into());
        }
        let slot = self
            .positions
            .get_mut(index)
            .ok_or_else(|| format!("Geometry particle {index} does not exist"))?;
        *slot = position;
        Ok(())
    }

    /// Replace the world rotation of one particle.
    pub fn set_r(&mut self, index: usize, rotation: FQuat) -> Result<(), String> {
        if !rotation.0.iter().all(|value| value.is_finite()) {
            return Err("Geometry particle rotation must be finite".into());
        }
        let slot = self
            .rotations
            .get_mut(index)
            .ok_or_else(|| format!("Geometry particle {index} does not exist"))?;
        *slot = rotation;
        Ok(())
    }

    /// Return the bounds of one particle.
    pub fn get_bounds(&self, index: usize) -> Result<FAABB3, String> {
        self.bounds
            .get(index)
            .copied()
            .ok_or_else(|| format!("Geometry particle {index} does not exist"))
    }

    /// Replace the bounds of one particle.
    pub fn set_bounds(&mut self, index: usize, bounds: FAABB3) -> Result<(), String> {
        let slot = self
            .bounds
            .get_mut(index)
            .ok_or_else(|| format!("Geometry particle {index} does not exist"))?;
        *slot = bounds;
        Ok(())
    }

    /// Refresh point bounds for every geometry particle from its position.
    pub fn update_bounds(&mut self) -> Result<(), String> {
        for (index, position) in self.positions.iter().enumerate() {
            self.bounds[index] = FAABB3::new(*position, *position);
        }
        Ok(())
    }
}
