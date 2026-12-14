use chaos::{FCapsule, FTriangleMeshImplicitObject};

/// Check time of impact for a floor, wall, edge and an inclined plane.
pub fn run() -> Result<(), String> {
    let config=ue_core::config::FConfigFile::parse(br#"[/Script/Engine.CollisionProfile]
+DefaultChannelResponses=(Channel=ECC_GameTraceChannel2,Name="Use",DefaultResponse=ECR_Ignore,bTraceType=True)
+Profiles=(Name="Barrier",CollisionEnabled=QueryOnly,CustomResponses=((Channel="Use",Response=ECR_Block)))
+EditProfiles=(Name="Barrier",CustomResponses=((Channel="Camera",Response=ECR_Overlap)))
"#).map_err(|e|format!("Trace channel fixture: {e}"))?;
    let profiles = ue_engine::collision_profile::UCollisionProfile::from_config(&[&config])
        .map_err(|e| format!("Read trace channels: {e}"))?;
    let response = ue_engine::body_instance::FBodyInstance::default().resolve(&profiles, "Barrier");
    use ue_engine::sphere_component::ECollisionResponse;
    assert_eq!(profiles.trace_channel(2), Some("Use"));
    assert_eq!(response.response("Use"), ECollisionResponse::Block);
    assert_eq!(response.response("camera"), ECollisionResponse::Overlap);
    let capsule = FCapsule {
        radius: 1.,
        half_height: 2.,
    };
    let faces = [
        [[-10., -10., 0.], [10., -10., 0.], [0., 10., 0.]],
        [[5., -5., 0.], [5., 5., 0.], [5., 0., 10.]],
        [[-10., -10., -10.], [10., -10., -10.], [0., 10., 0.]],
    ];
    let tree = geometry_core::TMeshAABBTree3::build(&faces);
    let mesh = FTriangleMeshImplicitObject {
        tree: &tree,
        faces: &faces,
    };
    let (_, hit) = mesh
        .raycast_filtered([0., 0., 8.], [0., 0., -1.], 8., |_| true)
        .ok_or("Ray missed floor at endpoint")?;
    assert_eq!(hit.distance, 8.);
    assert_eq!(hit.normal, [0., 0., 1.]);
    let (face, below) = mesh
        .raycast_filtered([0., 0., 8.], [0., 0., -1.], 15., |i| i != 0)
        .ok_or("Filtered floor occluded slope")?;
    assert_eq!(face, 2);
    assert!(below.distance > hit.distance);
    let mut points: Vec<_> = (0..8)
        .map(|i| std::array::from_fn(|k| if i & (1 << k) == 0 { -1. } else { 1. }))
        .collect();
    points.push([0.; 3]);
    let hull = chaos::convex_builder::build(&points).map_err(|e| format!("Box hull: {e}"))?;
    assert_eq!(hull.len(), 12);
    assert!(hull.iter().flatten().all(|&index| index < 8));
    let mut adjustment = [0.; 3];
    mesh.overlap_filtered(
        capsule,
        [0., 0., 1.75],
        |id| id == 0,
        |contact| {
            contact.resolve(&mut adjustment);
        },
    );
    assert!((adjustment[2] - 0.25).abs() < 1e-6);
    let ground = mesh
        .sweep_geom(capsule, [0., 0., 8.], [0., 0., -1.], 10.)
        .ok_or("Missing floor")?;
    assert!((ground.distance - 6.).abs() < 1e-5 && ground.normal[2] > 0.999);
    let wall = mesh
        .sweep_geom(capsule, [0., 0., 3.], [1., 0., 0.], 8.)
        .ok_or("Missing wall")?;
    assert!((wall.distance - 4.).abs() < 1e-5 && wall.normal[0] < -0.999);
    assert!(
        mesh.sweep_geom(capsule, [0., 0., 3.], [-1., 0., 0.], 8.)
            .is_none()
    );
    let edge = mesh
        .sweep_geom(capsule, [0., 10.6, 5.], [0., 0., -1.], 6.)
        .ok_or("Missing rounded edge")?;
    assert!((edge.distance - 3.2).abs() < 1e-4);
    let slope = mesh
        .sweep_geom(capsule, [0., 0., -2.], [0., 0., -1.], 6.)
        .ok_or("Missing ramp")?;
    assert!((slope.distance - (2. - 1.25_f64.sqrt())).abs() < 1e-5);
    Ok(())
}
