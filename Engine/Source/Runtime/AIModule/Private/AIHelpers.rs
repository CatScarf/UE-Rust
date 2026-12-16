use ue_core::transform::FVector;

/// Return the location in `locations` nearest to `origin`, or `None` when empty matching UE 6 FAISystem::FindClosestLocation.
pub fn find_closest_location(origin: FVector, locations: &[FVector]) -> Option<FVector> {
    let mut best: Option<(FVector, f64)> = None;
    for &cand in locations {
        let dx = origin[0] - cand[0];
        let dy = origin[1] - cand[1];
        let dz = origin[2] - cand[2];
        let dsq = dx * dx + dy * dy + dz * dz;
        if best.is_none_or(|b| dsq < b.1) {
            best = Some((cand, dsq));
        }
    }
    best.map(|(p, _)| p)
}

/// Test whether `target_location` falls inside the vision cone matching UE 6 FAISystem::CheckIsTargetInSightCone.
pub fn check_is_target_in_sight_cone(
    start_location: FVector,
    cone_dir_normal: FVector,
    peripheral_vision_angle_cos: f32,
    cone_dir_backward_offset: f32,
    near_clip_radius_sq: f32,
    far_clip_radius_sq: f32,
    target_location: FVector,
) -> bool {
    let offset = f64::from(cone_dir_backward_offset);
    let base = if offset.abs() <= 1.0e-6 {
        start_location
    } else {
        [
            start_location[0] - cone_dir_normal[0] * offset,
            start_location[1] - cone_dir_normal[1] * offset,
            start_location[2] - cone_dir_normal[2] * offset,
        ]
    };
    let to_target = [
        target_location[0] - base[0],
        target_location[1] - base[1],
        target_location[2] - base[2],
    ];
    let dist_sq =
        to_target[0] * to_target[0] + to_target[1] * to_target[1] + to_target[2] * to_target[2];
    if dist_sq <= f64::from(far_clip_radius_sq) && dist_sq >= f64::from(near_clip_radius_sq) {
        if dist_sq < 1.0e-8 {
            return true;
        }
        let inv_len = 1.0 / dist_sq.sqrt();
        let dot = (to_target[0] * cone_dir_normal[0]
            + to_target[1] * cone_dir_normal[1]
            + to_target[2] * cone_dir_normal[2])
            * inv_len;
        return dot > f64::from(peripheral_vision_angle_cos);
    }
    false
}

/// Extract signed planar yaw angle in radians from `vector` matching UE 6 UE::AI::GetYawFromVector.
pub fn get_yaw_from_vector(vector: FVector) -> Option<f32> {
    let size_sq = vector[0] * vector[0] + vector[1] * vector[1];
    if size_sq <= 1.0e-8 {
        return None;
    }
    let inv = 1.0 / size_sq.sqrt();
    let nx = vector[0] * inv;
    let ny = vector[1] * inv;
    let clamped = nx.clamp(-1.0, 1.0);
    let sign = if ny < 0.0 { -1.0 } else { 1.0 };
    Some((sign * clamped.acos()) as f32)
}
