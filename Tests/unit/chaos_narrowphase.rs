use chaos::FImplicitBox3;
use chaos::contact_points_misc_shapes::{
    compute_swept_contact_toi_and_phi_at_target_penetration,
    compute_swept_contact_toi_and_phi_at_target_penetration_from_vectors,
    legacy_compute_swept_contact_toi_and_phi_at_target_penetration,
};
use chaos::epa::{EEPAResult, epa};

/// Compare two floating point values with an absolute tolerance.
fn close(left: f64, right: f64, tolerance: f64) -> bool {
    (left - right).abs() <= tolerance
}

/// Verify EPA penetration, direction, witnesses and failure results.
fn epa_overlap() -> Result<(), String> {
    let first = FImplicitBox3::axis_aligned([0.; 3], [1.; 3])
        .map_err(|error| format!("Build first box: {error}"))?;
    let second = FImplicitBox3::axis_aligned([0.5, 0., 0.], [1.; 3])
        .map_err(|error| format!("Build second box: {error}"))?;
    let result = epa(&first, &second, 1e-3);
    assert!(matches!(
        result.result,
        EEPAResult::Ok | EEPAResult::MaxIterations
    ));
    assert!(result.penetration > 0.);
    assert!(result.direction[0] > 0.9);
    assert!(result.witness_a.iter().all(|value| value.is_finite()));
    assert!(result.witness_b.iter().all(|value| value.is_finite()));
    assert!(result.penetration <= 1.6);
    let separated = FImplicitBox3::axis_aligned([3., 0., 0.], [1.; 3])
        .map_err(|error| format!("Build separated box: {error}"))?;
    let result = epa(&first, &separated, 1e-3);
    assert_eq!(result.result, EEPAResult::BadInitialSimplex);
    assert!(close(result.penetration, 0., 1e-12));
    let invalid = epa(&first, &second, 0.);
    assert_eq!(invalid.result, EEPAResult::Degenerate);
    let unnormalized = FImplicitBox3::axis_aligned([0.; 3], [2.; 3])
        .map_err(|error| format!("Build larger box: {error}"))?;
    assert_eq!(epa(&first, &unnormalized, 1e-3).result, EEPAResult::Ok);
    Ok(())
}

/// Verify swept-contact TOI and phi helpers.
fn swept_contact_helpers() -> Result<(), String> {
    let mut toi = 0.;
    let mut phi = 0.;
    let hit = compute_swept_contact_toi_and_phi_at_target_penetration(
        -1., 10., 4., 0., 0.1, &mut toi, &mut phi,
    );
    assert!(hit);
    assert!(close(toi, 0.41, 1e-9));
    assert!(close(phi, -0.1, 1e-9));

    let (vector_hit, vector_toi, vector_phi) =
        compute_swept_contact_toi_and_phi_at_target_penetration_from_vectors(
            [0., 0., 1.],
            [0., 0., -1.],
            10.,
            4.,
            0.,
            0.1,
        );
    assert!(vector_hit);
    assert!(close(vector_toi, toi, 1e-9));
    assert!(close(vector_phi, phi, 1e-9));

    let mut legacy_toi = 0.4;
    let mut legacy_phi = 0.;
    legacy_compute_swept_contact_toi_and_phi_at_target_penetration(
        -1.,
        10.,
        0.,
        0.1,
        &mut legacy_toi,
        &mut legacy_phi,
    );
    assert!(close(legacy_toi, 0.41, 1e-9));
    assert!(close(legacy_phi, -0.1, 1e-9));
    let mut ignored_toi = 2.;
    let mut ignored_phi = 0.5;
    legacy_compute_swept_contact_toi_and_phi_at_target_penetration(
        -1.,
        10.,
        0.,
        0.1,
        &mut ignored_toi,
        &mut ignored_phi,
    );
    assert!(close(ignored_toi, 2., 1e-12));
    assert!(close(ignored_phi, 0.5, 1e-12));

    let mut miss_toi = 0.;
    let mut miss_phi = 0.;
    assert!(!compute_swept_contact_toi_and_phi_at_target_penetration(
        1.,
        10.,
        4.,
        0.,
        0.1,
        &mut miss_toi,
        &mut miss_phi,
    ));
    Ok(())
}

/// Run all narrow-phase EPA and swept contact unit checks.
pub fn run() -> Result<(), String> {
    epa_overlap().map_err(|error| format!("EPA overlap: {error}"))?;
    swept_contact_helpers().map_err(|error| format!("Swept contact helpers: {error}"))?;
    Ok(())
}
