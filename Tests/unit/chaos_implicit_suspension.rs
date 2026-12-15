use chaos::FCollisionShape;
use chaos::cylinder::FCylinder;
use chaos::height_field::FHeightField;
use chaos::implicit_object_scaled::TImplicitObjectScaled;
use chaos::implicit_object_transformed::TImplicitObjectTransformed;
use chaos::implicit_object_union::FImplicitObjectUnion;
use chaos::particle_handle::FPBDRigidParticles;
use chaos::pbd_suspension_constraint_types::FPBDSuspensionSettings;
use chaos::pbd_suspension_constraints::FPBDSuspensionConstraints;
use chaos::sphere::TSphere;

/// Compare two floating point values with an absolute tolerance.
fn close(left: f64, right: f64, tolerance: f64) -> bool {
    (left - right).abs() <= tolerance
}

/// Build the identity quaternion.
fn identity() -> ue_core::transform::FQuat {
    ue_core::transform::FQuat([0., 0., 0., 1.])
}

/// Verify sphere and cylinder signed distances, bounds and raycasts.
fn primitive_shapes() -> Result<(), String> {
    let sphere = TSphere::new([0.; 3], 2.).map_err(|error| format!("Build sphere: {error}"))?;
    assert!(close(sphere.signed_distance([4., 0., 0.]), 2., 1e-12));
    assert_eq!(sphere.closest_point([4., 0., 0.]), [2., 0., 0.]);
    let bounds = sphere.get_bounding_box();
    assert_eq!(bounds.min, [-2., -2., -2.]);
    assert_eq!(bounds.max, [2., 2., 2.]);
    let hit = sphere
        .raycast([-5., 0., 0.], [1., 0., 0.], 10.)
        .ok_or("Sphere ray missed")?;
    assert!(close(hit.entry, 3., 1e-9));
    assert!(close(hit.exit, 7., 1e-9));
    assert!(sphere.raycast([0., 5., 0.], [1., 0., 0.], 2.).is_none());
    assert!(TSphere::new([0.; 3], 0.).is_err());

    let cylinder =
        FCylinder::new([0.; 3], 1., 2.).map_err(|error| format!("Build cylinder: {error}"))?;
    assert!(close(cylinder.signed_distance([3., 0., 0.]), 2., 1e-12));
    assert!(close(cylinder.signed_distance([0., 0., 0.]), -1., 1e-12));
    assert!(close(cylinder.signed_distance([0., 0., 2.]), 0., 1e-12));
    let bounds = cylinder.get_bounding_box();
    assert_eq!(bounds.min, [-1., -1., -2.]);
    assert_eq!(bounds.max, [1., 1., 2.]);
    let hit = cylinder
        .raycast([-5., 0., 0.], [1., 0., 0.], 10.)
        .ok_or("Cylinder side ray missed")?;
    assert!(close(hit.entry, 4., 1e-9));
    assert!(close(hit.exit, 6., 1e-9));
    let hit = cylinder
        .raycast([0., 0., 5.], [0., 0., -1.], 10.)
        .ok_or("Cylinder cap ray missed")?;
    assert!(close(hit.entry, 3., 1e-9));
    assert!(close(hit.exit, 7., 1e-9));
    assert!(FCylinder::new([0.; 3], -1., 2.).is_err());
    Ok(())
}

/// Verify height field sampling, bounds and vertical raycast.
fn height_field() -> Result<(), String> {
    let field = FHeightField::new(vec![0., 1., 2., 3.], vec![0; 4], 2, 2, [2., 2., 1.])
        .map_err(|error| format!("Build height field: {error}"))?;
    assert!(close(field.get_height(3)?, 3., 1e-12));
    assert!(close(field.get_height_at(1, 0)?, 1., 1e-12));
    assert!(close(field.get_height_at_local([0.5, 0.5])?, 1.5, 1e-12));
    assert_eq!(field.get_num_rows(), 2);
    assert_eq!(field.get_num_cols(), 2);
    assert_eq!(field.get_material_indices().len(), 4);
    let bounds = field.get_bounding_box();
    assert_eq!(bounds.min, [0., 0., 0.]);
    assert_eq!(bounds.max, [2., 2., 3.]);
    assert!(close(field.signed_distance([1., 1., 1.5]), 0., 1e-12));
    let hit = field
        .raycast([1., 1., 10.], [0., 0., -1.], 20., 0.)
        .map_err(|error| format!("Height field ray: {error}"))?
        .ok_or("Height field ray missed")?;
    assert!(close(hit.0, 8.5, 1e-3));
    assert!(close(hit.1[2], 1.5, 1e-3));
    assert!(hit.2[2] > 0.5);
    assert_eq!(hit.3, 0);
    assert!(field.get_height_at(2, 0).is_err());
    assert!(FHeightField::new(vec![0., 1.], vec![0; 2], 2, 2, [1.; 3]).is_err());
    Ok(())
}

/// Verify scaled, transformed and union implicit wrappers.
fn wrapper_shapes() -> Result<(), String> {
    let box_shape = chaos::FImplicitBox3::axis_aligned([0.; 3], [1.; 3])
        .map_err(|error| format!("Build wrapper box: {error}"))?;
    let scaled = TImplicitObjectScaled::new(box_shape, [2.; 3])
        .map_err(|error| format!("Build scaled box: {error}"))?;
    assert!(close(scaled.signed_distance([4., 0., 0.]), 2., 1e-12));
    assert_eq!(scaled.closest_point([4., 0., 0.]), [2., 0., 0.]);
    let bounds = scaled.get_bounding_box();
    assert_eq!(bounds.max, [2., 2., 2.]);
    let hit = scaled
        .raycast([-6., 0., 0.], [1., 0., 0.], 10.)
        .ok_or("Scaled ray missed")?;
    assert!(close(hit.entry, 4., 1e-9));
    assert!(TImplicitObjectScaled::new(box_shape, [0., 1., 1.]).is_err());

    let transformed = TImplicitObjectTransformed::new(box_shape, [2., 0., 0.], identity(), [1.; 3])
        .map_err(|error| format!("Build transformed box: {error}"))?;
    assert!(close(transformed.signed_distance([4., 0., 0.]), 1., 1e-12));
    assert_eq!(transformed.closest_point([4., 0., 0.]), [3., 0., 0.]);
    let hit = transformed
        .raycast([-5., 0., 0.], [1., 0., 0.], 10.)
        .ok_or("Transformed ray missed")?;
    assert!(close(hit.entry, 6., 1e-9));

    let shifted = chaos::FImplicitBox3::axis_aligned([2., 0., 0.], [1.; 3])
        .map_err(|error| format!("Build shifted box: {error}"))?;
    let union = FImplicitObjectUnion::new(vec![box_shape, shifted])
        .map_err(|error| format!("Build implicit union: {error}"))?;
    assert_eq!(union.num_objects(), 2);
    assert!(close(union.signed_distance([0., 0., 0.]), -1., 1e-12));
    assert!(close(
        union
            .raycast([2., 0., 3.], [0., 0., -1.], 5.)
            .map(|hit| hit.entry)
            .unwrap_or(9.),
        2.,
        1e-9
    ));
    assert!(FImplicitObjectUnion::new(vec![]).is_err());
    Ok(())
}

/// Verify suspension spring, hardstop, result capture and validation.
fn suspension() -> Result<(), String> {
    let shape =
        FCollisionShape::sphere(0.5).map_err(|error| format!("Build body sphere: {error}"))?;
    let mut particles = FPBDRigidParticles::new();
    particles
        .add_dynamic(shape.clone(), 1., [0., 0., 0.], identity())
        .map_err(|error| format!("Add body: {error}"))?;
    particles
        .add_static(shape.clone(), [0., 0., -2.], identity())
        .map_err(|error| format!("Add ground: {error}"))?;
    assert!(!FPBDSuspensionSettings::default().enabled);
    let settings = FPBDSuspensionSettings {
        enabled: true,
        axis: [0., 0., 1.],
        target: [0., 0., 0.],
        spring_preload: 2.,
        spring_stiffness: 100.,
        ..Default::default()
    };
    let mut constraints = FPBDSuspensionConstraints::new();
    let index = constraints.add_constraint(0, Some(1), settings);
    assert_eq!(constraints.num_constraints(), 1);
    constraints
        .set_constraint_position(index, [0., 0., -1.])
        .map_err(|error| format!("Set constraint position: {error}"))?;
    constraints
        .solve(&mut particles, 0.1, 1)
        .map_err(|error| format!("Solve suspension: {error}"))?;
    let body = particles.get(0).ok_or("Missing suspension body")?;
    assert!(body.linear_velocity[2] > 0.);
    let result = constraints
        .get_results(index)
        .map_err(|error| format!("Get suspension result: {error}"))?;
    assert!(close(result.length, 1., 1e-9));
    assert!(result.net_push_out[2] > 0.);

    let mut hardstop_particles = FPBDRigidParticles::new();
    hardstop_particles
        .add_dynamic(shape.clone(), 1., [0., 0., 0.], identity())
        .map_err(|error| format!("Add hardstop body: {error}"))?;
    let mut hardstop_settings = settings;
    hardstop_settings.spring_preload = 1.;
    hardstop_settings.spring_stiffness = 0.;
    hardstop_settings.spring_damping = 0.;
    hardstop_settings.min_length = 0.;
    hardstop_settings.max_length = 0.5;
    hardstop_settings.hardstop_stiffness = 2.;
    hardstop_settings.hardstop_velocity_compensation = 0.;
    let mut hardstop = FPBDSuspensionConstraints::new();
    hardstop.add_constraint(0, None, hardstop_settings);
    hardstop
        .set_constraint_position(0, [0., 0., -1.])
        .map_err(|error| format!("Set hardstop position: {error}"))?;
    hardstop
        .solve(&mut hardstop_particles, 0.1, 1)
        .map_err(|error| format!("Solve hardstop: {error}"))?;
    let result = hardstop
        .get_results(0)
        .map_err(|error| format!("Get hardstop result: {error}"))?;
    assert!(result.hard_stop_net_impulse[2] > 0.);
    assert!(
        hardstop_particles
            .get(0)
            .ok_or("Missing hardstop body")?
            .linear_velocity[2]
            > 0.
    );

    hardstop
        .set_constraint_enabled(0, false)
        .map_err(|error| format!("Disable hardstop: {error}"))?;
    let before = hardstop_particles
        .get(0)
        .ok_or("Missing hardstop body")?
        .linear_velocity;
    hardstop
        .solve(&mut hardstop_particles, 0.1, 1)
        .map_err(|error| format!("Solve disabled suspension: {error}"))?;
    assert_eq!(
        hardstop_particles
            .get(0)
            .ok_or("Missing hardstop body")?
            .linear_velocity,
        before
    );
    let mut invalid_settings = settings;
    invalid_settings.axis = [0.; 3];
    let mut invalid = FPBDSuspensionConstraints::new();
    invalid.add_constraint(0, None, invalid_settings);
    let mut invalid_particles = FPBDRigidParticles::new();
    invalid_particles
        .add_dynamic(shape, 1., [0.; 3], identity())
        .map_err(|error| format!("Add invalid body: {error}"))?;
    assert!(invalid.solve(&mut invalid_particles, 0.1, 1).is_err());
    assert!(constraints.get_settings(9).is_err());
    assert!(constraints.solve(&mut particles, 0., 1).is_err());
    assert!(constraints.set_target(9, [0.; 3]).is_err());
    Ok(())
}

/// Run all implicit shape and suspension unit checks.
pub fn run() -> Result<(), String> {
    primitive_shapes().map_err(|error| format!("Primitive shapes: {error}"))?;
    height_field().map_err(|error| format!("Height field: {error}"))?;
    wrapper_shapes().map_err(|error| format!("Wrapper shapes: {error}"))?;
    suspension().map_err(|error| format!("Suspension: {error}"))?;
    Ok(())
}
