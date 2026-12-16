use crate::collision_constraint_flags::FIgnoreCollisionManager;

/// Particle data required by the broad phase collision filter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FParticleCollisionFilter {
    pub particle_id: u64,
    pub is_kinematic: bool,
    pub use_ignore_collision_manager: bool,
    pub disabled: bool,
    pub collision_group: i32,
}

impl Default for FParticleCollisionFilter {
    /// Construct a dynamic particle with unrestricted collisions.
    fn default() -> Self {
        Self {
            particle_id: 0,
            is_kinematic: false,
            use_ignore_collision_manager: true,
            disabled: false,
            collision_group: 0,
        }
    }
}

/// Return whether two particles should be considered in the broad phase.
pub fn particle_pair_broad_phase_filter(
    particle1: &FParticleCollisionFilter,
    particle2: &FParticleCollisionFilter,
    ignore_collision_manager: Option<&FIgnoreCollisionManager>,
) -> bool {
    if particle1.particle_id == particle2.particle_id {
        return false;
    }
    if particle1.disabled || particle2.disabled {
        return false;
    }
    if particle1.is_kinematic && particle2.is_kinematic {
        return false;
    }
    if particle1.collision_group == -1 || particle2.collision_group == -1 {
        return false;
    }
    if particle1.collision_group != 0
        && particle2.collision_group != 0
        && particle1.collision_group != particle2.collision_group
    {
        return false;
    }
    if (particle1.use_ignore_collision_manager || particle2.use_ignore_collision_manager)
        && let Some(manager) = ignore_collision_manager
        && manager.is_ignored(particle1.particle_id, particle2.particle_id)
    {
        return false;
    }
    true
}
