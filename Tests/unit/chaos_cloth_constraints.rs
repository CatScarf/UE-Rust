use chaos::pbd_axial_spring_constraints::FPBDAxialSpringConstraints;
use chaos::pbd_bending_constraints::{FPBDBendingConstraints, calc_angle};
use chaos::pbd_long_range_constraints::{FPBDLongRangeConstraints, FTether};
use chaos::pbd_spherical_constraint::FPBDSphericalConstraint;
use chaos::xpbd_bending_constraints::FXPBDBendingConstraints;

/// Compare two floating point values with an absolute tolerance.
fn close(left: f64, right: f64, tolerance: f64) -> bool {
    (left - right).abs() <= tolerance
}

/// Verify axial spring projection, barycentric weighting and rest resets.
fn axial_springs() -> Result<(), String> {
    let mut springs = FPBDAxialSpringConstraints::new(0, 3, vec![[0, 1, 2]], vec![0.5])
        .map_err(|error| format!("Build axial springs: {error}"))?;
    springs
        .reset_rest_lengths(&[[1., 0., 0.], [0., 0., 0.], [0., 0., 0.]])
        .map_err(|error| format!("Reset axial rest: {error}"))?;
    assert!(close(springs.get_dists()[0], 1., 1e-12));
    springs
        .set_properties(0.5)
        .map_err(|error| format!("Set axial stiffness: {error}"))?;
    let mut positions = vec![[2., 0., 0.], [0., 0., 0.], [0., 0., 0.]];
    springs
        .apply(&mut positions, &[1., 1., 1.], 0.1, 1)
        .map_err(|error| format!("Apply axial springs: {error}"))?;
    assert!(close(positions[0][0], 1.666_666_666_666_666_7, 1e-9));
    assert!(close(positions[1][0], 0.166_666_666_666_666_66, 1e-9));
    assert!(close(positions[2][0], 0.166_666_666_666_666_66, 1e-9));
    assert_eq!(springs.get_constraints(), &[[0, 1, 2]]);
    assert_eq!(springs.get_barys(), &[0.5]);
    assert!(close(springs.get_stiffness(), 0.5, 1e-12));
    assert!(FPBDAxialSpringConstraints::new(0, 3, vec![[0, 1, 2]], vec![]).is_err());
    assert!(FPBDAxialSpringConstraints::new(0, 2, vec![[0, 1, 2]], vec![0.5]).is_err());
    assert!(FPBDAxialSpringConstraints::new(0, 3, vec![[0, 1, 2]], vec![2.]).is_err());
    assert!(springs.apply(&mut positions, &[1., 1., 1.], 0., 1).is_err());
    Ok(())
}

/// Verify spherical inflation clamping and scale handling.
fn spherical_constraint() -> Result<(), String> {
    let mut sphere = FPBDSphericalConstraint::new(0, 1, vec![[0., 0., 0.]], 1., 0., vec![0.])
        .map_err(|error| format!("Build spherical constraint: {error}"))?;
    let mut positions = vec![[2., 0., 0.]];
    sphere
        .apply(&mut positions, &[1.], 0.1, 1)
        .map_err(|error| format!("Apply spherical constraint: {error}"))?;
    assert_eq!(positions[0], [1., 0., 0.]);
    let mut inside = vec![[0.5, 0., 0.]];
    sphere
        .apply(&mut inside, &[1.], 0.1, 1)
        .map_err(|error| format!("Apply inside sphere: {error}"))?;
    assert_eq!(inside[0], [0.5, 0., 0.]);
    sphere
        .set_scale(2.)
        .map_err(|error| format!("Set sphere scale: {error}"))?;
    assert!(close(sphere.get_scale(), 2., 1e-12));
    assert!(close(sphere.get_radius(0)?, 2., 1e-12));
    let mut boundary = vec![[2., 0., 0.]];
    sphere
        .apply(&mut boundary, &[1.], 0.1, 1)
        .map_err(|error| format!("Apply scaled sphere: {error}"))?;
    assert_eq!(boundary[0], [2., 0., 0.]);
    assert_eq!(sphere.get_animation_positions()[0], [0., 0., 0.]);
    assert!(FPBDSphericalConstraint::new(0, 1, vec![], 1., 0., vec![0.]).is_err());
    assert!(sphere.get_radius(5).is_err());
    assert!(sphere.set_scale(-1.).is_err());
    Ok(())
}

/// Verify XPBD bending angle reduction, lambdas and rest updates.
fn xpbd_bending() -> Result<(), String> {
    let mut bending = FXPBDBendingConstraints::new(0, 4, vec![[0, 1, 2, 3]], vec![0.])
        .map_err(|error| format!("Build XPBD bending: {error}"))?;
    bending
        .set_properties(1.0e4, 0., 1.0e4, 0.)
        .map_err(|error| format!("Set XPBD bending: {error}"))?;
    let mut positions = vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
    let initial = calc_angle(positions[0], positions[1], positions[2], positions[3]);
    bending
        .apply(&mut positions, &[1.; 4], 0.1, 4)
        .map_err(|error| format!("Apply XPBD bending: {error}"))?;
    let final_angle = calc_angle(positions[0], positions[1], positions[2], positions[3]);
    assert!(final_angle < initial);
    assert_eq!(bending.get_lambdas().len(), 1);
    assert!(bending.get_lambdas()[0] < 0.);
    assert_eq!(bending.get_lambdas_damping().len(), 1);
    assert_eq!(bending.get_constraints(), &[[0, 1, 2, 3]]);
    assert!(close(bending.get_stiffness(), 1.0e4, 1e-6));
    assert!(close(bending.get_buckling_ratio(), 0., 1e-12));
    assert!(close(bending.get_damping_ratio(), 0., 1e-12));
    bending
        .reset_rest_lengths(&positions)
        .map_err(|error| format!("Reset XPBD rest: {error}"))?;
    assert!(close(bending.get_rest_angles()[0], final_angle, 1e-9));
    assert!(bending.set_properties(0., 0., 1., 0.).is_err());
    assert!(FXPBDBendingConstraints::new(0, 4, vec![[0, 1, 2, 3]], vec![]).is_err());
    Ok(())
}

/// Verify existing long-range tether and PBD bending constraints alongside XPBD.
fn existing_cloth_constraints() -> Result<(), String> {
    let tether = FPBDLongRangeConstraints::new(
        vec![FTether {
            start_index: 0,
            end_index: 1,
            ref_length: 1.,
        }],
        0,
        2,
        1.,
        1.,
    )
    .map_err(|error| format!("Build tethers: {error}"))?;
    let mut positions = vec![[0., 0., 0.], [5., 0., 0.]];
    tether
        .apply_constraints(&mut positions, &[0., 1.], 0.1, 1)
        .map_err(|error| format!("Apply tethers: {error}"))?;
    assert!(close(positions[1][0], 1., 1e-12));

    let mut bending = FPBDBendingConstraints::new(vec![[0, 1, 2, 3]], vec![0.], 0, 4, 0.5, 0., 1.)
        .map_err(|error| format!("Build PBD bending: {error}"))?;
    let mut positions = vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
    let initial = calc_angle(positions[0], positions[1], positions[2], positions[3]);
    bending
        .apply_constraints(&mut positions, &[1.; 4], 0.1, 4)
        .map_err(|error| format!("Apply PBD bending: {error}"))?;
    assert!(calc_angle(positions[0], positions[1], positions[2], positions[3]) < initial);
    Ok(())
}

/// Run all cloth constraint unit checks.
pub fn run() -> Result<(), String> {
    axial_springs().map_err(|error| format!("Axial springs: {error}"))?;
    spherical_constraint().map_err(|error| format!("Spherical constraint: {error}"))?;
    xpbd_bending().map_err(|error| format!("XPBD bending: {error}"))?;
    existing_cloth_constraints().map_err(|error| format!("Existing cloth constraints: {error}"))?;
    Ok(())
}
