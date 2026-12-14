use chaos::{FCapsule, FTriangleMeshImplicitObject};

/// Check time of impact for a floor, wall, edge and an inclined plane.
pub fn run() -> Result<(), String> {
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
