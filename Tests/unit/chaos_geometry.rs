use chaos::plane::TPlane;
use chaos::simplex::FSimplex;
use chaos::triangle::TTriangle;

/// Compare two floating point values with an absolute tolerance.
fn close(left: f64, right: f64, tolerance: f64) -> bool {
    (left - right).abs() <= tolerance
}

/// Verify plane signed distance, projection and ray intersection.
fn plane_geometry() -> Result<(), String> {
    let default_plane = TPlane::default();
    assert_eq!(default_plane.normal, [0., 0., 1.]);
    let plane =
        TPlane::new([1., 0., 0.], [2., 0., 0.]).map_err(|error| format!("Build plane: {error}"))?;
    assert_eq!(plane.normal, [1., 0., 0.]);
    assert!(close(plane.signed_distance([4., 5., 6.]), 3., 1e-12));
    assert_eq!(plane.project([4., 5., 6.]), [1., 5., 6.]);
    let (t, point) = plane
        .line_intersect([0., 0., 0.], [2., 0., 0.])
        .ok_or("Plane ray missed")?;
    assert!(close(t, 0.5, 1e-12));
    assert_eq!(point, [1., 0., 0.]);
    assert!(plane.line_intersect([0., 0., 0.], [0., 1., 0.]).is_none());
    assert!(TPlane::new([0.; 3], [0.; 3]).is_err());
    assert!(TPlane::new([f64::NAN, 0., 0.], [0., 0., 1.]).is_err());
    Ok(())
}

/// Verify triangle normals, area, barycentric conversion and projection.
fn triangle_geometry() -> Result<(), String> {
    let triangle = TTriangle::new([[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]]);
    assert_eq!(triangle.get_vertex(2)?, [0., 1., 0.]);
    assert!(triangle.get_vertex(3).is_err());
    assert_eq!(triangle.get_normal(), [0., 0., 1.]);
    assert!(close(triangle.get_area(), 0.5, 1e-12));
    let centroid = triangle.get_centroid();
    assert!(close(centroid[0], 1. / 3., 1e-12));
    assert!(close(centroid[1], 1. / 3., 1e-12));
    assert!(close(centroid[2], 0., 1e-12));
    let barycentric = triangle.to_barycentric([0.25, 0.25, 2.]);
    assert!(close(barycentric[0], 0.5, 1e-12));
    assert!(close(barycentric[1], 0.25, 1e-12));
    assert!(close(barycentric[2], 0.25, 1e-12));
    assert_eq!(triangle.from_barycentric(barycentric), [0.25, 0.25, 0.]);
    assert_eq!(triangle.project_point([0.25, 0.25, 2.]), [0.25, 0.25, 0.]);
    assert_eq!(triangle.project_point([-1., -1., 0.]), [0., 0., 0.]);
    let degenerate = TTriangle::default();
    assert_eq!(degenerate.get_normal(), [0., 0., 0.]);
    assert!(close(degenerate.get_area(), 0., 1e-12));
    Ok(())
}

/// Verify simplex index storage and reset behavior.
fn simplex_storage() -> Result<(), String> {
    let simplex = FSimplex::new(&[2, 1, 3]).map_err(|error| format!("Build simplex: {error}"))?;
    assert_eq!(simplex.num_verts, 3);
    assert_eq!(simplex.get(0)?, 2);
    assert_eq!(simplex.get(1)?, 1);
    assert_eq!(simplex.idxs, [2, 1, 3, 0]);
    assert!(simplex.get(3).is_err());
    assert!(FSimplex::new(&[0, 1, 2, 3, 4]).is_err());
    let mut reset = simplex;
    reset.reset();
    assert_eq!(reset.num_verts, 0);
    assert_eq!(reset.idxs, [0; 4]);
    assert!(reset.get(0).is_err());
    Ok(())
}

/// Run all Chaos geometry primitive checks.
pub fn run() -> Result<(), String> {
    plane_geometry().map_err(|error| format!("Plane geometry: {error}"))?;
    triangle_geometry().map_err(|error| format!("Triangle geometry: {error}"))?;
    simplex_storage().map_err(|error| format!("Simplex storage: {error}"))?;
    Ok(())
}
