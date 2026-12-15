use chaos::FCollisionShape;
use chaos::external_collision_data::{EventEmitterFlag, FBaseEventFlag, FBreakingData};
use chaos::external_collision_data::{FCollidingData, FRemovalData, FSleepingData};
use chaos::geometry_particles::TGeometryParticlesImp;
use chaos::particle_handle::FPBDRigidParticles;
use chaos::pbd_rigid_dynamic_spring_constraints::FPBDRigidDynamicSpringConstraints;
use chaos::simulation_space::{FSimulationSpace, FSimulationSpaceSettings};

/// Compare two floating point values with an absolute tolerance.
fn close(left: f64, right: f64, tolerance: f64) -> bool {
    (left - right).abs() <= tolerance
}

/// Build the identity quaternion.
fn identity() -> ue_core::transform::FQuat {
    ue_core::transform::FQuat([0., 0., 0., 1.])
}

/// Verify simulation space defaults and enable control.
fn simulation_space() -> Result<(), String> {
    let space = FSimulationSpace::default();
    assert_eq!(space.linear_acceleration, [0.; 3]);
    assert_eq!(space.angular_velocity, [0.; 3]);
    let mut settings = FSimulationSpaceSettings::default();
    assert!(!settings.is_enabled());
    assert!(close(settings.master_alpha, 0., 1e-12));
    assert!(close(settings.alpha, 0., 1e-12));
    assert!(close(settings.linear_acceleration_alpha, 1., 1e-12));
    assert!(close(settings.coriolis_alpha, 1., 1e-12));
    assert!(close(settings.centrifugal_alpha, 1., 1e-12));
    assert!(close(settings.euler_alpha, 1., 1e-12));
    assert!(close(settings.angular_acceleration_alpha, 1., 1e-12));
    assert!(close(settings.linear_velocity_alpha, 1., 1e-12));
    assert!(close(settings.angular_velocity_alpha, 1., 1e-12));
    assert_eq!(settings.external_linear_ether_drag, [0.; 3]);
    settings.set_enabled(true);
    assert!(settings.is_enabled());
    Ok(())
}

/// Verify geometry particle storage and bounds updates.
fn geometry_particles() -> Result<(), String> {
    let mut particles = TGeometryParticlesImp::new();
    assert_eq!(particles.num_particles(), 0);
    let index = particles
        .add_particle([1., 0., 0.], identity(), 0.5)
        .map_err(|error| format!("Add geometry particle: {error}"))?;
    assert_eq!(index, 0);
    assert_eq!(particles.num_particles(), 1);
    assert_eq!(particles.get_x(0)?, [1., 0., 0.]);
    assert_eq!(particles.get_r(0)?.0, identity().0);
    assert!(close(particles.get_inv_m(0)?, 0.5, 1e-12));
    let bounds = particles.get_bounds(0)?;
    assert_eq!(bounds.min, [1., 0., 0.]);
    particles
        .set_x(0, [2., 1., 0.])
        .map_err(|error| format!("Set geometry position: {error}"))?;
    particles
        .set_bounds(0, chaos::FAABB3::new([0.; 3], [1.; 3]))
        .map_err(|error| format!("Set geometry bounds: {error}"))?;
    assert_eq!(particles.get_bounds(0)?.max, [1.; 3]);
    particles
        .update_bounds()
        .map_err(|error| format!("Update geometry bounds: {error}"))?;
    assert_eq!(particles.get_bounds(0)?.min, [2., 1., 0.]);
    assert!(
        particles
            .add_particle([f64::NAN, 0., 0.], identity(), 1.)
            .is_err()
    );
    assert!(particles.get_x(9).is_err());
    assert!(particles.set_x(9, [0.; 3]).is_err());
    Ok(())
}

/// Verify dynamic spring creation limits, swap removal and projection.
fn dynamic_springs() -> Result<(), String> {
    let shape = FCollisionShape::sphere(0.5).map_err(|error| format!("Build sphere: {error}"))?;
    let mut particles = FPBDRigidParticles::new();
    particles
        .add_dynamic(shape.clone(), 1., [0., 0., 0.], identity())
        .map_err(|error| format!("Add spring particle: {error}"))?;
    particles
        .add_dynamic(shape, 1., [2., 0., 0.], identity())
        .map_err(|error| format!("Add spring particle: {error}"))?;
    let mut springs = FPBDRigidDynamicSpringConstraints::new();
    assert!(close(springs.get_creation_threshold(), 0., 1e-12));
    assert_eq!(springs.get_max_springs(), 0);
    springs
        .set_creation_threshold(3.)
        .map_err(|error| format!("Set creation threshold: {error}"))?;
    springs
        .set_max_springs(1)
        .map_err(|error| format!("Set max springs: {error}"))?;
    assert_eq!(springs.num_constraints(), 0);
    assert_eq!(
        springs
            .add_constraint(0, 1)
            .map_err(|error| format!("Add spring: {error}"))?,
        0
    );
    assert!(springs.add_constraint(0, 1).is_err());
    assert!(springs.add_constraint(1, 0).is_err());
    assert_eq!(springs.get_constrained_particles(0)?, [0, 1]);
    springs
        .set_rest_length(0, 1.)
        .map_err(|error| format!("Set rest length: {error}"))?;
    springs
        .set_stiffness(0.5)
        .map_err(|error| format!("Set spring stiffness: {error}"))?;
    springs
        .apply_constraints(&mut particles, 0.1, 1)
        .map_err(|error| format!("Apply dynamic springs: {error}"))?;
    let first = particles.get(0).ok_or("Missing first spring particle")?;
    let second = particles.get(1).ok_or("Missing second spring particle")?;
    assert!(close(first.position[0], 0.25, 1e-9));
    assert!(close(second.position[0], 1.75, 1e-9));
    springs
        .remove_constraint(0)
        .map_err(|error| format!("Remove spring: {error}"))?;
    assert_eq!(springs.num_constraints(), 0);
    assert!(springs.remove_constraint(0).is_err());
    assert!(springs.apply_constraints(&mut particles, 0., 1).is_err());
    assert!(springs.set_rest_length(9, 1.).is_err());
    Ok(())
}

/// Verify collision, breaking, sleeping and removal event data defaults.
fn external_collision_data() -> Result<(), String> {
    assert_eq!(
        FBaseEventFlag::compute_emitter_flag(false, false),
        EventEmitterFlag::EmptyDispatcher
    );
    assert_eq!(
        FBaseEventFlag::compute_emitter_flag(true, false),
        EventEmitterFlag::OwnDispatcher
    );
    assert_eq!(
        FBaseEventFlag::compute_emitter_flag(false, true),
        EventEmitterFlag::GlobalDispatcher
    );
    assert_eq!(
        FBaseEventFlag::compute_emitter_flag(true, true),
        EventEmitterFlag::BothDispatcher
    );
    let mut flag = FBaseEventFlag::default();
    assert_eq!(flag.emitter_flag, EventEmitterFlag::OwnDispatcher);
    flag.set_emitter_flag(true, true);
    assert_eq!(flag.emitter_flag, EventEmitterFlag::BothDispatcher);

    let colliding = FCollidingData::default();
    assert_eq!(colliding.location, [0.; 3]);
    assert_eq!(colliding.shape_index1, -1);
    assert_eq!(colliding.shape_index2, -1);
    assert!(!colliding.b_probe);
    assert_eq!(colliding.proxy1, None);
    let breaking = FBreakingData::default();
    assert_eq!(breaking.location, [0.; 3]);
    assert_eq!(breaking.base.emitter_flag, EventEmitterFlag::OwnDispatcher);
    assert_eq!(breaking.transform_group_index, -1);
    assert!(!breaking.b_from_crumble);
    let sleeping = FSleepingData::default();
    assert!(sleeping.sleeping);
    assert_eq!(sleeping.proxy, None);
    let removal = FRemovalData::default();
    assert!(close(removal.mass, 0., 1e-12));
    assert_eq!(removal.location, [0.; 3]);
    assert_eq!(removal.proxy, None);
    Ok(())
}

/// Run all particle, simulation space, dynamic spring and event data checks.
pub fn run() -> Result<(), String> {
    simulation_space().map_err(|error| format!("Simulation space: {error}"))?;
    geometry_particles().map_err(|error| format!("Geometry particles: {error}"))?;
    dynamic_springs().map_err(|error| format!("Dynamic springs: {error}"))?;
    external_collision_data().map_err(|error| format!("External collision data: {error}"))?;
    Ok(())
}
