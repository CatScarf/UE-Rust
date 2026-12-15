use crate::particle_handle::FPBDRigidParticles;
use crate::particle_pair_mid_phase::FParticlePairMidPhase;
use crate::pbd_collision_constraints::FPBDCollisionConstraints;

/// Allocator managing mid-phase pairs and their generated collision constraints.
#[derive(Clone, Debug, Default)]
pub struct FCollisionConstraintAllocator {
    pairs: Vec<FParticlePairMidPhase>,
    constraints: FPBDCollisionConstraints,
}

impl FCollisionConstraintAllocator {
    /// Construct an empty collision constraint allocator.
    pub fn new() -> Self {
        Self::default()
    }

    /// Add one particle pair for mid-phase collision detection.
    pub fn add_pair(&mut self, particle0: usize, particle1: usize) -> Result<usize, String> {
        let pair = FParticlePairMidPhase::new(particle0, particle1)?;
        self.pairs.push(pair);
        Ok(self.pairs.len() - 1)
    }

    /// Return the number of tracked mid-phase pairs.
    pub fn num_pairs(&self) -> usize {
        self.pairs.len()
    }

    /// Borrow one tracked mid-phase pair.
    pub fn get_pair(&self, index: usize) -> Result<&FParticlePairMidPhase, String> {
        self.pairs
            .get(index)
            .ok_or_else(|| format!("Mid-phase pair {index} does not exist"))
    }

    /// Regenerate all collision constraints from the tracked particle pairs.
    pub fn generate_constraints(
        &mut self,
        particles: &FPBDRigidParticles,
    ) -> Result<usize, String> {
        self.constraints.clear();
        let mut added = 0;
        for index in 0..self.pairs.len() {
            let contact = self.pairs[index]
                .update_contact(particles)
                .map_err(|error| format!("Mid-phase pair {index} failed: {error}"))?;
            if let Some(constraint) = contact {
                self.constraints.add_constraint_instance(constraint);
                added += 1;
            }
        }
        Ok(added)
    }

    /// Borrow the current collision constraint container.
    pub fn constraints(&self) -> &FPBDCollisionConstraints {
        &self.constraints
    }

    /// Borrow the current collision constraint container mutably.
    pub fn constraints_mut(&mut self) -> &mut FPBDCollisionConstraints {
        &mut self.constraints
    }

    /// Solve all generated collision constraints.
    pub fn solve(
        &mut self,
        particles: &mut FPBDRigidParticles,
        dt: f64,
        iterations: usize,
    ) -> Result<(), String> {
        self.constraints.solve(particles, dt, iterations)
    }

    /// Clear generated constraints while keeping tracked pairs.
    pub fn clear_constraints(&mut self) {
        self.constraints.clear();
    }
}
