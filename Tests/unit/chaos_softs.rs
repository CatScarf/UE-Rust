use chaos::blended_xpbd_corotated_constraints::FBlendedXPBDCorotatedTetrahedralConstraints;
use chaos::pbd_shape_constraints::FPBDShapeConstraints;
use chaos::pbd_spring_constraints::FPBDSpringConstraints;
use chaos::pbd_volume_constraint::FPBDVolumeConstraint;
use chaos::xpbd_spring_constraints::FXPBDSpringConstraints;
use ue_core::transform::FVector;

/// Compare two floating point values with an absolute tolerance.
fn close(left: f64, right: f64, tolerance: f64) -> bool {
    (left - right).abs() <= tolerance
}

/// Compute the signed tetrahedron volume of four points.
fn tetra_volume(points: [FVector; 4]) -> f64 {
    let a: FVector = std::array::from_fn(|axis| points[1][axis] - points[0][axis]);
    let b: FVector = std::array::from_fn(|axis| points[2][axis] - points[0][axis]);
    let c: FVector = std::array::from_fn(|axis| points[3][axis] - points[0][axis]);
    let cross = [
        b[1] * c[2] - b[2] * c[1],
        b[2] * c[0] - b[0] * c[2],
        b[0] * c[1] - b[1] * c[0],
    ];
    (a[0] * cross[0] + a[1] * cross[1] + a[2] * cross[2]) / 6.
}

/// Verify PBD and XPBD distance spring projections.
fn springs() -> Result<(), String> {
    let mut pbd = FPBDSpringConstraints::new(0, 2, vec![[0, 1]], vec![1.])
        .map_err(|error| format!("Build PBD springs: {error}"))?;
    let mut positions = vec![[0., 0., 0.], [3., 0., 0.]];
    pbd.set_stiffness(0.5)
        .map_err(|error| format!("Set PBD stiffness: {error}"))?;
    pbd.apply(&mut positions, &[0., 1.], 0.1, 1)
        .map_err(|error| format!("Apply PBD springs: {error}"))?;
    assert!(close(positions[1][0], 2., 1e-12));
    assert_eq!(pbd.get_constraints(), &[[0, 1]]);
    assert!(close(pbd.get_stiffness(), 0.5, 1e-12));
    pbd.reset_rest_lengths(&positions)
        .map_err(|error| format!("Reset PBD rest: {error}"))?;
    assert!(close(pbd.get_rest_lengths()[0], 2., 1e-12));
    assert!(FPBDSpringConstraints::new(0, 2, vec![[0, 1]], vec![]).is_err());
    assert!(FPBDSpringConstraints::new(0, 2, vec![[0, 2]], vec![1.]).is_err());

    let mut xpbd = FXPBDSpringConstraints::new(0, 2, vec![[0, 1]], vec![1.])
        .map_err(|error| format!("Build XPBD springs: {error}"))?;
    xpbd.set_properties(1.0e6, 0.)
        .map_err(|error| format!("Set XPBD springs: {error}"))?;
    let mut positions = vec![[0., 0., 0.], [3., 0., 0.]];
    xpbd.apply(&mut positions, &[0., 1.], 0.1, 1)
        .map_err(|error| format!("Apply XPBD springs: {error}"))?;
    assert!(close(positions[1][0], 1.0002, 1e-3));
    assert_eq!(xpbd.get_lambdas().len(), 1);
    assert!(xpbd.get_lambdas()[0] < -1.9);
    assert!(close(xpbd.get_stiffness(), 1.0e6, 1e-6));
    assert!(close(xpbd.get_damping(), 0., 1e-12));
    assert!(xpbd.set_properties(0., 0.).is_err());
    assert_eq!(xpbd.get_constraints(), &[[0, 1]]);
    assert!(FXPBDSpringConstraints::new(0, 2, vec![[0, 1]], vec![]).is_err());
    assert!(xpbd.apply(&mut positions, &[0., 1.], 0., 1).is_err());
    Ok(())
}

/// Verify shape matching projections and target validation.
fn shape_constraints() -> Result<(), String> {
    let mut shape = FPBDShapeConstraints::new(0, 2, vec![[0., 0., 0.], [1., 1., 1.]], 0.5)
        .map_err(|error| format!("Build shape constraints: {error}"))?;
    let mut positions = vec![[0., 0., 0.], [2., 2., 2.]];
    shape
        .apply(&mut positions, &[0., 1.], 0.1, 1)
        .map_err(|error| format!("Apply shape constraints: {error}"))?;
    assert_eq!(positions[0], [0., 0., 0.]);
    assert!(close(positions[1][0], 1.5, 1e-12));
    assert_eq!(shape.get_target_positions()[1], [1., 1., 1.]);
    shape
        .set_properties(2.)
        .map_err(|error| format!("Set shape stiffness: {error}"))?;
    assert!(close(shape.get_stiffness(), 1., 1e-12));
    assert!(FPBDShapeConstraints::new(0, 2, vec![[0.; 3]], 1.).is_err());
    assert!(shape.apply(&mut positions, &[0., 1.], 0., 1).is_err());
    Ok(())
}

/// Verify tetrahedral volume preservation and validation.
fn volume_constraint() -> Result<(), String> {
    let mut constraint = FPBDVolumeConstraint::new(0, [0, 1, 2, 3], 1. / 6., 1.)
        .map_err(|error| format!("Build volume constraint: {error}"))?;
    assert_eq!(constraint.get_indices(), [0, 1, 2, 3]);
    assert!(close(constraint.get_rest_volume(), 1. / 6., 1e-12));
    let mut positions = vec![[0., 0., 0.], [0.5, 0., 0.], [0., 1., 0.], [0., 0., 1.]];
    let initial = tetra_volume([positions[0], positions[1], positions[2], positions[3]]);
    constraint
        .apply(&mut positions, &[1.; 4], 0.1, 4)
        .map_err(|error| format!("Apply volume constraint: {error}"))?;
    let final_volume = tetra_volume([positions[0], positions[1], positions[2], positions[3]]);
    assert!(final_volume > initial);
    assert!(close(final_volume, 1. / 6., 0.05));
    constraint
        .set_properties(2.)
        .map_err(|error| format!("Set volume stiffness: {error}"))?;
    assert!(close(constraint.get_stiffness(), 1., 1e-12));
    let invalid = FPBDVolumeConstraint::new(0, [0, 1, 2, 9], 1., 1.)
        .map_err(|error| format!("Build invalid volume: {error}"))?;
    assert!(invalid.apply(&mut positions, &[1.; 4], 0.1, 1).is_err());
    assert!(FPBDVolumeConstraint::new(0, [0, 1, 2, 3], f64::NAN, 1.).is_err());
    Ok(())
}

/// Verify corotated tetrahedral shape matching and rest updates.
fn corotated_constraints() -> Result<(), String> {
    let rest = [[0., 0., 0.], [0., 0., 1.], [0., 1., 0.], [1., 0., 0.]];
    let mut constraint =
        FBlendedXPBDCorotatedTetrahedralConstraints::new(0, 4, vec![[0, 3, 2, 1]], vec![rest])
            .map_err(|error| format!("Build corotated constraints: {error}"))?;
    assert_eq!(constraint.get_constraints(), &[[0, 3, 2, 1]]);
    assert!(close(constraint.get_stiffness(), 1., 1e-12));
    assert!(close(constraint.get_blend(), 1., 1e-12));
    let mut positions = vec![[0., 0., 0.], [0.5, 0., 0.], [0., 1., 0.], [0., 0., 1.]];
    let initial = tetra_volume([positions[0], positions[1], positions[2], positions[3]]);
    constraint
        .apply(&mut positions, &[1.; 4], 0.1, 1)
        .map_err(|error| format!("Apply corotated: {error}"))?;
    let final_volume = tetra_volume([positions[0], positions[1], positions[2], positions[3]]);
    assert!(final_volume > initial);
    assert!(close(final_volume.abs(), 1. / 6., 1e-6));
    constraint
        .set_properties(1., 2.)
        .map_err(|error| format!("Set corotated blend: {error}"))?;
    assert!(close(constraint.get_blend(), 1., 1e-12));
    constraint
        .reset_rest_positions(&positions)
        .map_err(|error| format!("Reset corotated rest: {error}"))?;
    assert!(
        FBlendedXPBDCorotatedTetrahedralConstraints::new(0, 4, vec![[0, 3, 2, 1]], vec![]).is_err()
    );
    assert!(constraint.apply(&mut positions, &[1.; 4], 0., 1).is_err());
    Ok(())
}

/// Run all Softs / XPBD spring and volume unit checks.
pub fn run() -> Result<(), String> {
    springs().map_err(|error| format!("Springs: {error}"))?;
    shape_constraints().map_err(|error| format!("Shape constraints: {error}"))?;
    volume_constraint().map_err(|error| format!("Volume constraint: {error}"))?;
    corotated_constraints().map_err(|error| format!("Corotated constraints: {error}"))?;
    Ok(())
}
