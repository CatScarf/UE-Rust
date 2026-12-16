use mesh_utilities::FDistanceFieldBuildSettings;

/// Construct six clockwise cube faces in static mesh winding.
fn cube() -> Vec<[[f32; 3]; 3]> {
    let mut faces = Vec::with_capacity(12);
    for axis in 0..3 {
        for side in [-1., 1.] {
            let point = |s, t| {
                let mut p = [0.; 3];
                p[axis] = side;
                p[(axis + 1) % 3] = s * side;
                p[(axis + 2) % 3] = t;
                p
            };
            let a = point(-1., -1.);
            let b = point(-1., 1.);
            let c = point(1., 1.);
            let d = point(1., -1.);
            faces.extend([[a, b, c], [a, c, d]]);
        }
    }
    faces
}

/// Exercise nearest-point signs and shared voxel planes on independently traced mip levels.
pub fn measure() -> Result<(), String> {
    let start = std::time::Instant::now();
    let settings = FDistanceFieldBuildSettings {
        voxel_density: 7.,
        ..Default::default()
    };
    let faces = cube();
    let volume = settings
        .generate_signed_distance_field_volume_data([[-1.; 3], [1.; 3]], &faces, &[], &[])
        .map_err(|e| format!("Build cube distance field: {e}"))?
        .ok_or("Missing closed volume")?;
    let fine = volume.mip(0).ok_or("Missing fine field")?;
    let left = fine.brick([0, 0, 0]).ok_or("Missing first brick")?;
    let right = fine.brick([1, 0, 0]).ok_or("Missing second brick")?;
    for offset in (0..512).step_by(8) {
        if left[offset + 7] != right[offset] {
            return Err(format!("Discontinuous brick plane at {offset}"));
        }
    }
    let center = volume.distance_to_mesh_surface([0.; 3]);
    let normal = fine.gradient([1., 0., 0.]);
    if center >= 0. || normal[0] <= 0. || fine.sample([1.1, 0., 0.]) <= 0. {
        return Err(format!(
            "Invalid oriented distance field: center {center}, gradient {normal:?}"
        ));
    }
    let expected = volume.distance_to_mesh_surface([0.97, 0., 0.]);
    let mut scene =
        renderer::distance_field_streaming::FDistanceFieldSceneExtension::new(Default::default())
            .map_err(|e| format!("Initialize atlas: {e}"))?;
    let volume = std::sync::Arc::new(volume);
    let id = scene
        .add(std::sync::Arc::clone(&volume))
        .map_err(|e| format!("Register cube: {e}"))?;
    use renderer::distance_field_object_management::{
        FDistanceFieldObjectParameters, FGPUSceneInstanceIndex,
    };
    use renderer::distance_field_streaming::FDistanceFieldStreamingView;
    let mut transform = ue_core::transform::FTransform::identity();
    transform.translation = [1e9 + 0.125, -2e9 - 0.25, 300.];
    transform.scale = [-2., 3., 0.5];
    let params = FDistanceFieldObjectParameters::new(FGPUSceneInstanceIndex(7), transform);
    let object = scene
        .object_data(id, params)
        .map_err(|e| format!("Pack instance: {e}"))?
        .ok_or("Rejected cube instance")?;
    let views = [FDistanceFieldStreamingView::lumen(
        transform.translation,
        Default::default(),
    )];
    let point = object.world_to_volume(object.volume_to_world([0.75, 0.5, -0.25]));
    if point
        .into_iter()
        .zip([0.75, 0.5, -0.25])
        .any(|(a, b)| (a - b).abs() > 1e-5)
    {
        return Err(format!("Field transform mismatch {point:?}"));
    }
    for _ in 0..5 {
        let requests = scene.generate_streaming_requests(&views, &[object]);
        scene
            .update_distance_field_atlas(&requests)
            .map_err(|e| format!("Upload cube: {e}"))?;
    }
    let actual = scene
        .distance_to_mesh_surface(id, [0.97, 0., 0.])
        .map_err(|e| format!("Query cube: {e}"))?;
    if actual != expected || scene.resident_mips(id) != Some(3) {
        return Err(format!("Streamed cube differs: {actual} vs {expected}"));
    }
    let (resident, streamed) = volume.payloads();
    eprintln!(
        "Sparse mesh field resident={} streamed={} elapsed={:?}",
        resident.len(),
        streamed.len(),
        start.elapsed()
    );
    Ok(())
}
