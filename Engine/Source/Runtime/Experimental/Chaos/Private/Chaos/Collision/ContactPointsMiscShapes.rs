use ue_core::transform::FVector;

/// Interpret a GJK hit time and distance into swept-contact TOI and phi.
fn compute_swept_contact_phi_and_toi_helper(
    dir_dot_normal: f64,
    length: f64,
    hit_time: f64,
    out_toi: &mut f64,
    out_phi: &mut f64,
) {
    if hit_time >= 0. {
        let dot = -dir_dot_normal;
        *out_phi = (hit_time - length) * dot;
        *out_toi = if length.abs() > 1e-18 {
            hit_time / length
        } else {
            0.
        };
    } else {
        *out_phi = hit_time;
        *out_toi = 0.;
    }
}

/// Compute the separation at the start and end of a sweep from its TOI and phi.
fn compute_swept_contact_start_and_end_phi(
    toi: f64,
    phi: f64,
    dir_dot_normal: f64,
    length: f64,
    start_phi: &mut f64,
    end_phi: &mut f64,
) -> bool {
    *start_phi = f64::MAX;
    *end_phi = f64::MAX;
    if toi > 1. {
        return false;
    }
    if toi <= 0. {
        *start_phi = phi;
        *end_phi = *start_phi + dir_dot_normal * length;
    } else {
        *end_phi = phi;
        *start_phi = *end_phi - dir_dot_normal * length;
    }
    true
}

/// Compute the fraction of the sweep needed to reach a target separation.
fn compute_swept_contact_time_to_target_phi(
    start_phi: f64,
    end_phi: f64,
    ignore_phi: f64,
    target_phi: f64,
) -> f64 {
    if end_phi > ignore_phi {
        return f64::MAX;
    }
    if start_phi <= target_phi {
        return 0.;
    }
    let denominator = start_phi - end_phi;
    if denominator.abs() <= 1e-18 {
        return 0.;
    }
    ((start_phi - target_phi) / denominator).clamp(0., 1.)
}

/// Compute the sweep TOI and phi needed to reach a target penetration depth.
pub fn compute_swept_contact_toi_and_phi_at_target_penetration(
    dir_dot_normal: f64,
    sweep_length: f64,
    hit_distance: f64,
    ignore_penetration: f64,
    target_penetration: f64,
    out_toi: &mut f64,
    out_phi: &mut f64,
) -> bool {
    let mut hit_toi = 0.;
    let mut hit_phi = 0.;
    compute_swept_contact_phi_and_toi_helper(
        dir_dot_normal,
        sweep_length,
        hit_distance,
        &mut hit_toi,
        &mut hit_phi,
    );
    let mut start_phi = 0.;
    let mut end_phi = 0.;
    compute_swept_contact_start_and_end_phi(
        hit_toi,
        hit_phi,
        dir_dot_normal,
        sweep_length,
        &mut start_phi,
        &mut end_phi,
    );
    let ignore_phi = -ignore_penetration;
    let target_phi = -target_penetration;
    let target_toi =
        compute_swept_contact_time_to_target_phi(start_phi, end_phi, ignore_phi, target_phi);
    *out_toi = target_toi;
    *out_phi = if target_toi == 0. {
        start_phi
    } else {
        target_phi
    };
    *out_toi <= 1.
}

/// Compute swept-contact TOI and phi from contact normal and sweep direction vectors.
pub fn compute_swept_contact_toi_and_phi_at_target_penetration_from_vectors(
    contact_normal: FVector,
    direction: FVector,
    sweep_length: f64,
    hit_distance: f64,
    ignore_penetration: f64,
    target_penetration: f64,
) -> (bool, f64, f64) {
    let dir_dot_normal = contact_normal[0] * direction[0]
        + contact_normal[1] * direction[1]
        + contact_normal[2] * direction[2];
    let mut out_toi = 0.;
    let mut out_phi = 0.;
    let hit = compute_swept_contact_toi_and_phi_at_target_penetration(
        dir_dot_normal,
        sweep_length,
        hit_distance,
        ignore_penetration,
        target_penetration,
        &mut out_toi,
        &mut out_phi,
    );
    (hit, out_toi, out_phi)
}

/// Adjust an existing TOI and phi to reach the requested target penetration.
pub fn legacy_compute_swept_contact_toi_and_phi_at_target_penetration(
    dir_dot_normal: f64,
    length: f64,
    ignore_penetration: f64,
    target_penetration: f64,
    in_out_toi: &mut f64,
    in_out_phi: &mut f64,
) {
    if *in_out_toi <= 1. {
        if *in_out_toi != 0. {
            *in_out_phi = (1. - *in_out_toi) * length * dir_dot_normal;
        }
        let mut start_phi = 0.;
        let mut end_phi = 0.;
        compute_swept_contact_start_and_end_phi(
            *in_out_toi,
            *in_out_phi,
            dir_dot_normal,
            length,
            &mut start_phi,
            &mut end_phi,
        );
        *in_out_toi = compute_swept_contact_time_to_target_phi(
            start_phi,
            end_phi,
            -ignore_penetration,
            -target_penetration,
        );
        *in_out_phi = if *in_out_toi == 0. {
            start_phi
        } else {
            -target_penetration
        };
    }
}
