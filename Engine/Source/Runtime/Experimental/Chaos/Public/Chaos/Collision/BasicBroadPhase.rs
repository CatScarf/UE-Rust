use crate::bounding_volume::FAABB3;
use crate::particle_handle::FPBDRigidParticles;

/// Particle index pair type used by the basic broad phase.
pub type FParticlePair = [usize; 2];

/// Broad phase that checks explicit particle pairs and two particle lists.
#[derive(Clone, Debug, Default)]
pub struct FBasicBroadPhase {
    particle_pairs: Vec<FParticlePair>,
    particles_a: Vec<usize>,
    particles_b: Vec<usize>,
}

impl FBasicBroadPhase {
    /// Construct a basic broad phase from explicit pair and particle lists.
    pub fn new(
        particle_pairs: Vec<FParticlePair>,
        particles_a: Vec<usize>,
        particles_b: Vec<usize>,
    ) -> Self {
        Self {
            particle_pairs,
            particles_a,
            particles_b,
        }
    }

    /// Append one explicit pair to the broad phase.
    pub fn add_pair(&mut self, particle0: usize, particle1: usize) {
        self.particle_pairs.push([particle0, particle1]);
    }

    /// Report whether two bounds intersect.
    fn bounds_intersect(left: &FAABB3, right: &FAABB3) -> bool {
        (0..3).all(|axis| left.min[axis] <= right.max[axis] && right.min[axis] <= left.max[axis])
    }

    /// Emit every overlapping pair from explicit pairs and the A/B cross product.
    pub fn produce_overlaps(
        &self,
        particles: &FPBDRigidParticles,
        out_pairs: &mut Vec<FParticlePair>,
    ) -> Result<(), String> {
        for pair in &self.particle_pairs {
            let first = particles.get(pair[0]).ok_or_else(|| {
                format!("Broad phase pair references missing particle {}", pair[0])
            })?;
            let second = particles.get(pair[1]).ok_or_else(|| {
                format!("Broad phase pair references missing particle {}", pair[1])
            })?;
            if Self::bounds_intersect(&first.bounds, &second.bounds) {
                out_pairs.push([pair[0], pair[1]]);
            }
        }
        for &a in &self.particles_a {
            let first = particles
                .get(a)
                .ok_or_else(|| format!("Broad phase list A references missing particle {a}"))?;
            for &b in &self.particles_b {
                let second = particles
                    .get(b)
                    .ok_or_else(|| format!("Broad phase list B references missing particle {b}"))?;
                if Self::bounds_intersect(&first.bounds, &second.bounds) {
                    out_pairs.push([a, b]);
                }
            }
        }
        Ok(())
    }
}
